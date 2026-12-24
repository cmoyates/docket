//! The single writer.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use docket_domain::decision::{Disposition, ReviewDecision, current_disposition};
use docket_domain::evidence::Evidence;
use docket_domain::finding::Finding;
use docket_domain::id::{FindingId, ReviewId, RunId};
use docket_domain::review::ReviewStatus;
use docket_domain::run::{AnalysisRun, RunStatus};
use docket_domain::snapshot::ReviewSnapshot;
use docket_domain::text::Title;
use docket_domain::time::UnixMillis;
use rusqlite::{Connection, ErrorCode, OptionalExtension as _, Row, Transaction, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::migration::{MIGRATIONS, migrate};
use crate::records::{
    AuditEntry, AuditKind, ReviewRecord, ReviewSummary, RunOutcome, RunRecord, StoredReview,
    StoredSurface,
};

/// The database could not be used. Nothing was half-written.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("another Docket is using this data folder")]
    InUse,
    #[error("the review database was made by a newer Docket")]
    NewerDatabase,
    #[error("the data folder can't be created or read")]
    Folder(#[from] std::io::Error),
    #[error("the review database holds a damaged {0}")]
    Damaged(&'static str),
    #[error("the review database can't be read: it may be damaged")]
    NotADatabase,
    #[error("the review is not in the database")]
    UnknownReview,
    #[error("the review database failed")]
    Database(#[source] rusqlite::Error),
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::InUse,
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => Self::NotADatabase,
            _ => Self::Database(error),
        }
    }
}

type Result<T> = std::result::Result<T, StoreError>;

/// An open review database. It holds the file's lock until it is dropped.
#[derive(Debug)]
pub struct Store {
    connection: Connection,
}

fn encode<T: Serialize>(value: &T, what: &'static str) -> Result<String> {
    serde_json::to_string(value).map_err(|_| StoreError::Damaged(what))
}

fn decode<T: DeserializeOwned>(text: &str, what: &'static str) -> Result<T> {
    serde_json::from_str(text).map_err(|_| StoreError::Damaged(what))
}

impl Store {
    /// Opens the database in `folder`, creating both if needed.
    pub fn open(folder: &Path) -> Result<Self> {
        create_private_folder(folder)?;
        let path = folder.join("reviews.sqlite");
        let mut connection = Connection::open(&path)?;
        connection.busy_timeout(Duration::from_millis(250))?;
        connection.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        // Take the lock now, so that a second Docket fails here and not on its first write.
        connection.execute_batch("BEGIN EXCLUSIVE; COMMIT;")?;
        migrate(&mut connection, &path, MIGRATIONS)?;
        Ok(Self { connection })
    }

    /// Runs `change` and records `audit` in one transaction.
    fn write(
        &mut self,
        review_id: &ReviewId,
        audit: &AuditEntry,
        change: impl FnOnce(&Transaction<'_>) -> Result<()>,
    ) -> Result<()> {
        let transaction = self.connection.transaction()?;
        change(&transaction)?;
        append_audit(&transaction, review_id, audit)?;
        transaction.commit()?;
        Ok(())
    }

    /// Records an event that changes nothing else.
    pub fn audit(&mut self, review_id: &ReviewId, audit: &AuditEntry) -> Result<()> {
        self.write(review_id, audit, |_| Ok(()))
    }

    pub fn create_review(
        &mut self,
        review: &ReviewRecord,
        snapshot: &ReviewSnapshot,
        audit: &AuditEntry,
    ) -> Result<()> {
        self.write(&review.id, audit, |transaction| {
            let snapshot_id = insert_snapshot(transaction, &review.id, snapshot)?;
            transaction.execute(
                "INSERT INTO reviews (id, title, repository_path, target_ref, head_ref, status,
                 snapshot_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    review.id.as_str(),
                    review.title.as_str(),
                    review.repository_path.to_string_lossy(),
                    review.target_ref,
                    review.head_ref,
                    review.status.as_str(),
                    snapshot_id,
                    review.created_at.0,
                    review.updated_at.0,
                ],
            )?;
            Ok(())
        })
    }

    /// Moves a review to a newer snapshot. The older one, its runs and all decisions stay.
    pub fn replace_snapshot(
        &mut self,
        review_id: &ReviewId,
        snapshot: &ReviewSnapshot,
        status: ReviewStatus,
        audit: &AuditEntry,
    ) -> Result<()> {
        self.write(review_id, audit, |transaction| {
            let snapshot_id = insert_snapshot(transaction, review_id, snapshot)?;
            transaction.execute(
                "UPDATE reviews SET snapshot_id = ?2 WHERE id = ?1",
                params![review_id.as_str(), snapshot_id],
            )?;
            set_status(transaction, review_id, status, audit.recorded_at)
        })
    }

    pub fn set_review_status(
        &mut self,
        review_id: &ReviewId,
        status: ReviewStatus,
        audit: &AuditEntry,
    ) -> Result<()> {
        self.write(review_id, audit, |transaction| {
            set_status(transaction, review_id, status, audit.recorded_at)
        })
    }

    pub fn start_run(
        &mut self,
        run: &AnalysisRun,
        status: ReviewStatus,
        audit: &AuditEntry,
    ) -> Result<()> {
        let document = encode(run, "run")?;
        self.write(&run.review_id, audit, |transaction| {
            transaction.execute(
                "INSERT INTO runs (id, review_id, snapshot_id, position, document)
                 SELECT ?1, ?2, snapshot_id,
                   (SELECT COUNT(*) FROM runs WHERE review_id = ?2), ?3
                 FROM reviews WHERE id = ?2",
                params![run.id.as_str(), run.review_id.as_str(), document],
            )?;
            set_status(transaction, &run.review_id, status, audit.recorded_at)
        })
    }

    pub fn add_evidence(&mut self, run_id: &RunId, evidence: &Evidence) -> Result<()> {
        let document = encode(evidence, "evidence record")?;
        self.connection.execute(
            "INSERT INTO evidence (run_id, id, document) VALUES (?1, ?2, ?3)",
            params![run_id.as_str(), evidence.id.as_str(), document],
        )?;
        Ok(())
    }

    pub fn add_finding(&mut self, finding: &Finding) -> Result<()> {
        let document = encode(finding, "finding")?;
        self.connection.execute(
            "INSERT INTO findings (run_id, id, document) VALUES (?1, ?2, ?3)",
            params![finding.run_id.as_str(), finding.id.as_str(), document],
        )?;
        Ok(())
    }

    pub fn add_surface(&mut self, run_id: &RunId, surface: &StoredSurface) -> Result<()> {
        let document = encode(surface, "panel")?;
        self.connection.execute(
            "INSERT INTO surfaces (run_id, id, document) VALUES (?1, ?2, ?3)",
            params![run_id.as_str(), surface.id.as_str(), document],
        )?;
        Ok(())
    }

    /// Stores how a run ended, together with the review's status.
    pub fn finish_run(&mut self, outcome: &RunOutcome, audit: &AuditEntry) -> Result<()> {
        let run = &outcome.run;
        let document = encode(run, "run")?;
        self.write(&run.review_id, audit, |transaction| {
            transaction.execute(
                "UPDATE runs SET document = ?2 WHERE id = ?1",
                params![run.id.as_str(), document],
            )?;
            set_status(
                transaction,
                &run.review_id,
                outcome.review_status,
                audit.recorded_at,
            )
        })
    }

    pub fn add_decision(
        &mut self,
        decision: &ReviewDecision,
        status: ReviewStatus,
        audit: &AuditEntry,
    ) -> Result<()> {
        let document = encode(decision, "decision")?;
        self.write(&decision.review_id, audit, |transaction| {
            transaction.execute(
                "INSERT INTO decisions (review_id, document) VALUES (?1, ?2)",
                params![decision.review_id.as_str(), document],
            )?;
            set_status(transaction, &decision.review_id, status, audit.recorded_at)
        })
    }

    /// Every review, the most recently used first. A damaged review is an error for itself only.
    pub fn list_reviews(&self) -> Result<Vec<Result<ReviewSummary>>> {
        let mut statement = self
            .connection
            .prepare("SELECT id FROM reviews ORDER BY updated_at DESC, id")?;
        let ids: Vec<String> = statement
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ids
            .into_iter()
            .map(|id| {
                let id = ReviewId::new(id).map_err(|_| StoreError::Damaged("review"))?;
                self.load_review(&id).map(|stored| summarize(&stored))
            })
            .collect())
    }

    pub fn load_review(&self, id: &ReviewId) -> Result<StoredReview> {
        let (review, snapshot_id) = self
            .connection
            .query_row(
                "SELECT id, title, repository_path, target_ref, head_ref, status, created_at,
                 updated_at, snapshot_id FROM reviews WHERE id = ?1",
                [id.as_str()],
                |row| Ok((read_review(row)?, row.get::<_, i64>(8)?)),
            )
            .optional()?
            .ok_or(StoreError::UnknownReview)?;
        let snapshot: String = self.connection.query_row(
            "SELECT document FROM snapshots WHERE id = ?1",
            [snapshot_id],
            |row| row.get(0),
        )?;
        let runs = self
            .documents(
                "SELECT document FROM runs WHERE snapshot_id = ?1 ORDER BY position",
                snapshot_id,
                "run",
            )?
            .into_iter()
            .map(|run| self.load_run(run))
            .collect::<Result<_>>()?;
        Ok(StoredReview {
            review: review?,
            snapshot: decode(&snapshot, "snapshot")?,
            runs,
            decisions: self.documents(
                "SELECT document FROM decisions WHERE review_id = ?1 ORDER BY position",
                id.as_str(),
                "decision",
            )?,
            audit: self.load_audit(id)?,
        })
    }

    fn load_run(&self, run: AnalysisRun) -> Result<RunRecord> {
        let id = run.id.as_str();
        Ok(RunRecord {
            evidence: self.documents(
                "SELECT document FROM evidence WHERE run_id = ?1 ORDER BY rowid",
                id,
                "evidence record",
            )?,
            findings: self.documents(
                "SELECT document FROM findings WHERE run_id = ?1 ORDER BY rowid",
                id,
                "finding",
            )?,
            surfaces: self.documents(
                "SELECT document FROM surfaces WHERE run_id = ?1 ORDER BY rowid",
                id,
                "panel",
            )?,
            run,
        })
    }

    fn documents<T: DeserializeOwned>(
        &self,
        query: &str,
        key: impl rusqlite::ToSql,
        what: &'static str,
    ) -> Result<Vec<T>> {
        let mut statement = self.connection.prepare(query)?;
        let documents: Vec<String> = statement
            .query_map([key], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        documents.iter().map(|text| decode(text, what)).collect()
    }

    fn load_audit(&self, id: &ReviewId) -> Result<Vec<AuditEntry>> {
        let mut statement = self.connection.prepare(
            "SELECT kind, subject, recorded_at FROM audit_events WHERE review_id = ?1
             ORDER BY position",
        )?;
        let rows: Vec<(String, Option<String>, i64)> = statement
            .query_map([id.as_str()], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        rows.into_iter()
            .map(|(kind, subject, recorded_at)| {
                Ok(AuditEntry {
                    kind: AuditKind::ALL
                        .into_iter()
                        .find(|known| known.as_str() == kind)
                        .ok_or(StoreError::Damaged("audit event"))?,
                    subject,
                    recorded_at: UnixMillis(recorded_at),
                })
            })
            .collect()
    }

    /// Deletes everything about one review.
    pub fn delete_review(&mut self, id: &ReviewId) -> Result<()> {
        let transaction = self.connection.transaction()?;
        let id = id.as_str();
        transaction.execute("INSERT INTO erasures (review_id) VALUES (?1)", [id])?;
        for table in ["evidence", "findings", "surfaces"] {
            transaction.execute(
                &format!(
                    "DELETE FROM {table} WHERE run_id IN (SELECT id FROM runs WHERE review_id = ?1)"
                ),
                [id],
            )?;
        }
        for table in ["runs", "decisions", "audit_events", "snapshots"] {
            transaction.execute(&format!("DELETE FROM {table} WHERE review_id = ?1"), [id])?;
        }
        let deleted = transaction.execute("DELETE FROM reviews WHERE id = ?1", [id])?;
        transaction.execute("DELETE FROM erasures WHERE review_id = ?1", [id])?;
        if deleted == 0 {
            return Err(StoreError::UnknownReview);
        }
        transaction.commit()?;
        Ok(())
    }
}

fn insert_snapshot(
    transaction: &Transaction<'_>,
    review_id: &ReviewId,
    snapshot: &ReviewSnapshot,
) -> Result<i64> {
    transaction.execute(
        "INSERT INTO snapshots (review_id, document) VALUES (?1, ?2)",
        params![review_id.as_str(), encode(snapshot, "snapshot")?],
    )?;
    Ok(transaction.last_insert_rowid())
}

fn set_status(
    transaction: &Transaction<'_>,
    review_id: &ReviewId,
    status: ReviewStatus,
    now: UnixMillis,
) -> Result<()> {
    let changed = transaction.execute(
        "UPDATE reviews SET status = ?2, updated_at = ?3 WHERE id = ?1",
        params![review_id.as_str(), status.as_str(), now.0],
    )?;
    if changed == 1 {
        Ok(())
    } else {
        Err(StoreError::UnknownReview)
    }
}

fn append_audit(
    transaction: &Transaction<'_>,
    review_id: &ReviewId,
    audit: &AuditEntry,
) -> Result<()> {
    transaction.execute(
        "INSERT INTO audit_events (review_id, recorded_at, kind, subject) VALUES (?1, ?2, ?3, ?4)",
        params![
            review_id.as_str(),
            audit.recorded_at.0,
            audit.kind.as_str(),
            audit.subject,
        ],
    )?;
    Ok(())
}

fn read_review(row: &Row<'_>) -> rusqlite::Result<Result<ReviewRecord>> {
    let damaged = || StoreError::Damaged("review");
    let (id, title): (String, String) = (row.get(0)?, row.get(1)?);
    let (path, target_ref, head_ref): (String, String, String) =
        (row.get(2)?, row.get(3)?, row.get(4)?);
    let status: String = row.get(5)?;
    let (created_at, updated_at) = (row.get(6)?, row.get(7)?);
    let build = || {
        Ok(ReviewRecord {
            id: ReviewId::new(id).map_err(|_| damaged())?,
            title: Title::new(title).map_err(|_| damaged())?,
            repository_path: PathBuf::from(path),
            target_ref,
            head_ref,
            status: ReviewStatus::ALL
                .into_iter()
                .find(|known| known.as_str() == status)
                .ok_or_else(damaged)?,
            created_at: UnixMillis(created_at),
            updated_at: UnixMillis(updated_at),
        })
    };
    Ok(build())
}

fn summarize(stored: &StoredReview) -> ReviewSummary {
    let latest = stored
        .runs
        .iter()
        .rev()
        .find(|record| matches!(record.run.status, RunStatus::Completed { .. }));
    let findings: BTreeSet<&FindingId> = latest
        .iter()
        .flat_map(|record| &record.findings)
        .map(|finding| &finding.id)
        .collect();
    let undecided = |id: &&FindingId| {
        let decisions = stored
            .decisions
            .iter()
            .filter(|decision| decision.finding_id == **id);
        current_disposition(decisions) == Disposition::Undecided
    };
    ReviewSummary {
        review: stored.review.clone(),
        repository_name: stored.snapshot.repository.display_name.to_string(),
        changed_files: stored.snapshot.files.len(),
        undecided_findings: findings.into_iter().filter(undecided).count(),
    }
}

/// Creates `folder` so that only its owner can look inside: it will name private repositories.
fn create_private_folder(folder: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}
