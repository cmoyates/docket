//! What survives closing the database, and what the database refuses.

use docket_domain::digest::ContentDigest;
use docket_domain::id::{ReviewId, RunId};
use docket_domain::path::ObjectId;
use docket_domain::review::ReviewStatus;
use docket_domain::run::{AnalysisRun, RunStatus};
use docket_domain::snapshot::{RepositoryRef, ReviewSnapshot};
use docket_domain::text::{Name, Title};
use docket_domain::time::UnixMillis;
use docket_store::{AuditEntry, AuditKind, ReviewRecord, Store, StoreError};
use rusqlite::Connection;

#[cfg(test)]
mod support {
    use super::*;

    pub(super) fn review_id() -> ReviewId {
        ReviewId::new("review_1").expect("valid")
    }

    pub(super) fn audit(kind: AuditKind) -> AuditEntry {
        AuditEntry {
            kind,
            subject: None,
            recorded_at: UnixMillis(5),
        }
    }

    pub(super) fn snapshot(head: &str) -> ReviewSnapshot {
        ReviewSnapshot {
            repository: RepositoryRef {
                identity: ContentDigest::of_bytes(b"repository"),
                display_name: Name::new("atlas").expect("valid"),
            },
            base: ObjectId::new("a".repeat(40)).expect("valid"),
            head: ObjectId::new(head.repeat(40)).expect("valid"),
            files: Vec::new(),
            created_at: UnixMillis(1),
        }
    }

    pub(super) fn store_with_review(folder: &std::path::Path) -> Store {
        let mut store = Store::open(folder).expect("opens");
        let review = ReviewRecord {
            id: review_id(),
            title: Title::new("Change").expect("valid"),
            repository_path: "/tmp/atlas".into(),
            target_ref: "main".to_owned(),
            head_ref: "topic".to_owned(),
            status: ReviewStatus::InputsLocked,
            created_at: UnixMillis(1),
            updated_at: UnixMillis(1),
        };
        store
            .create_review(&review, &snapshot("b"), &audit(AuditKind::ReviewOpened))
            .expect("creates");
        store
    }

    pub(super) fn run() -> AnalysisRun {
        AnalysisRun {
            id: RunId::new("run_1").expect("valid"),
            review_id: review_id(),
            base: snapshot("b").base,
            head: snapshot("b").head,
            provider: None,
            status: RunStatus::Running,
            started_at: UnixMillis(2),
            finished_at: None,
        }
    }
}

#[test]
fn a_review_reads_back_the_same_after_reopening() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut store = support::store_with_review(folder.path());
    store
        .start_run(
            &support::run(),
            ReviewStatus::Analyzing,
            &support::audit(AuditKind::AnalysisStarted),
        )
        .expect("starts");
    let before = store.load_review(&support::review_id()).expect("loads");
    drop(store);

    let store = Store::open(folder.path()).expect("reopens");
    let after = store.load_review(&support::review_id()).expect("loads");
    assert_eq!(before, after);
    assert_eq!(after.review.status, ReviewStatus::Analyzing);
    assert_eq!(after.runs.len(), 1);
    assert_eq!(after.audit.len(), 2);
}

#[test]
fn a_second_writer_is_refused_while_the_first_is_open() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let first = Store::open(folder.path()).expect("opens");
    assert!(matches!(Store::open(folder.path()), Err(StoreError::InUse)));
    drop(first);
    assert!(Store::open(folder.path()).is_ok());
}

#[test]
fn a_failed_change_leaves_no_audit_event_behind() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut store = support::store_with_review(folder.path());
    let start = |store: &mut Store| {
        store.start_run(
            &support::run(),
            ReviewStatus::Analyzing,
            &support::audit(AuditKind::AnalysisStarted),
        )
    };
    start(&mut store).expect("starts");
    assert!(start(&mut store).is_err(), "the run exists already");
    let stored = store.load_review(&support::review_id()).expect("loads");
    assert_eq!((stored.runs.len(), stored.audit.len()), (1, 2));
}

#[test]
fn history_cannot_be_rewritten_but_a_review_can_be_deleted() {
    let folder = tempfile::tempdir().expect("temporary directory");
    drop(support::store_with_review(folder.path()));
    let path = folder.path().join("reviews.sqlite");
    let connection = Connection::open(&path).expect("opens");
    for change in [
        "UPDATE audit_events SET kind = 'x'",
        "DELETE FROM audit_events",
        "UPDATE snapshots SET document = '{}'",
        "DELETE FROM snapshots",
    ] {
        assert!(connection.execute(change, []).is_err(), "{change}");
    }
    drop(connection);

    let mut store = Store::open(folder.path()).expect("opens");
    store.delete_review(&support::review_id()).expect("deletes");
    assert!(store.list_reviews().expect("lists").is_empty());
    assert!(matches!(
        store.load_review(&support::review_id()),
        Err(StoreError::UnknownReview)
    ));
}

#[test]
fn a_newer_snapshot_hides_older_runs_but_keeps_them() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut store = support::store_with_review(folder.path());
    store
        .start_run(
            &support::run(),
            ReviewStatus::Analyzing,
            &support::audit(AuditKind::AnalysisStarted),
        )
        .expect("starts");
    store
        .replace_snapshot(
            &support::review_id(),
            &support::snapshot("c"),
            ReviewStatus::InputsLocked,
            &support::audit(AuditKind::InputsLocked),
        )
        .expect("replaces");
    let stored = store.load_review(&support::review_id()).expect("loads");
    assert_eq!(stored.snapshot, support::snapshot("c"));
    assert_eq!(stored.runs, []);
    drop(store);
    let connection = Connection::open(folder.path().join("reviews.sqlite")).expect("opens");
    let runs: i64 = connection
        .query_row("SELECT COUNT(*) FROM runs", [], |row| row.get(0))
        .expect("counts");
    assert_eq!(runs, 1);
}

#[test]
fn damage_is_reported_and_confined_to_its_review() {
    let folder = tempfile::tempdir().expect("temporary directory");
    drop(support::store_with_review(folder.path()));
    let connection = Connection::open(folder.path().join("reviews.sqlite")).expect("opens");
    connection
        .execute("UPDATE reviews SET status = 'nonsense'", [])
        .expect("damages the review");
    drop(connection);
    let store = Store::open(folder.path()).expect("opens");
    let listed = store.list_reviews().expect("lists");
    assert!(matches!(listed[..], [Err(StoreError::Damaged("review"))]));
    drop(store);

    std::fs::write(
        folder.path().join("reviews.sqlite"),
        "not a database, at all",
    )
    .expect("overwrites");
    assert!(matches!(
        Store::open(folder.path()),
        Err(StoreError::NotADatabase)
    ));
}

#[cfg(unix)]
#[test]
fn the_data_folder_is_private() {
    use std::os::unix::fs::PermissionsExt as _;

    let parent = tempfile::tempdir().expect("temporary directory");
    let folder = parent.path().join("docket");
    drop(Store::open(&folder).expect("opens"));
    let mode = std::fs::metadata(&folder)
        .expect("exists")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
}
