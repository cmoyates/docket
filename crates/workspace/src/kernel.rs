//! The review lifecycle. Every change goes to the store first and to memory after, so what is on
//! screen is never ahead of what a restart would bring back.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use docket_analysis::{AnalysisProvider, AnalysisRequest, IntakeStep, RunIntake, SessionEvent};
use docket_domain::decision::{DecisionAction, ReviewDecision};
use docket_domain::digest::ContentDigest;
use docket_domain::id::{DecisionId, FindingId, ReviewId, RunId};
use docket_domain::review::{InvalidTransition, ReviewEvent, ReviewStatus};
use docket_domain::run::{AnalysisRun, FailureCategory, RunStatus};
use docket_domain::text::{Prose, Title};
use docket_domain::time::UnixMillis;
use docket_fixtures::{FixtureError, auth_regression};
use docket_git::{GitError, LoadedSnapshot, Repository};
use docket_store::{
    AuditEntry, AuditKind, ReviewRecord, ReviewSummary, RunOutcome, RunRecord, Store, StoreError,
    StoredSurface, SurfaceContent,
};
use docket_surfaces::SurfaceError;

use crate::breakdown::Reading;
use crate::open_review::{ActiveRun, Ending, NewReview, OpenReview, Sources};

/// How long a provider may stay silent, in milliseconds.
const SILENCE_LIMIT: i64 = 30_000;
/// How long a run may take, in milliseconds.
const RUN_LIMIT: i64 = 10 * 60_000;
/// How long to wait before saving the end of a run again, in milliseconds.
const SAVE_RETRY_PAUSE: i64 = 5_000;

/// Something the reviewer asked for didn't happen. The messages are safe to log: they hold no
/// path, title or source text.
#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error(transparent)]
    Git(#[from] GitError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("the demo repository could not be built")]
    Demo(#[from] FixtureError),
    #[error(transparent)]
    Transition(#[from] InvalidTransition),
    #[error("this provider would send code to another machine, and Docket can't ask you yet")]
    ConsentNeeded,
    #[error("no review is open")]
    NothingOpen,
    #[error("the source of this review is no longer available")]
    SourceMissing,
    #[error("the finding is not in this review")]
    UnknownFinding,
    #[error("the note is longer than 4000 characters, or holds a control character")]
    InvalidNote,
    #[error("the change has no title Docket can show")]
    InvalidTitle,
}

type Result<T> = std::result::Result<T, WorkspaceError>;

/// The application core: the store, the provider, and at most one open review.
#[derive(Debug)]
pub struct Workspace {
    folder: PathBuf,
    store: Store,
    provider: Box<dyn AnalysisProvider>,
    open: Option<OpenReview>,
}

const fn entry(kind: AuditKind, now: UnixMillis) -> AuditEntry {
    AuditEntry {
        kind,
        subject: None,
        recorded_at: now,
    }
}

fn entry_about(kind: AuditKind, subject: &impl ToString, now: UnixMillis) -> AuditEntry {
    AuditEntry {
        kind,
        subject: Some(subject.to_string()),
        recorded_at: now,
    }
}

/// Logs an audit event. Only identifiers and event names go to the log.
fn log(review_id: &ReviewId, audit: &AuditEntry) {
    tracing::info!(
        event = audit.kind.as_str(),
        review_id = review_id.as_str(),
        subject = audit.subject.as_deref(),
    );
}

/// Runs a read of the repository and logs how long it took.
fn timed<T>(event: &'static str, read: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = read();
    let duration_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    tracing::info!(event, duration_ms);
    result
}

impl Workspace {
    /// Opens the data in `folder`, which holds one database.
    pub fn open(folder: &Path, provider: Box<dyn AnalysisProvider>) -> Result<Self> {
        Ok(Self {
            folder: folder.to_owned(),
            store: Store::open(folder)?,
            provider,
            open: None,
        })
    }

    pub const fn current(&self) -> Option<&OpenReview> {
        self.open.as_ref()
    }

    /// Every review, the most recent first. Damaged ones are counted, not hidden.
    pub fn reviews(&self) -> Result<(Vec<ReviewSummary>, usize)> {
        let (mut readable, mut damaged) = (Vec::new(), 0);
        for summary in self.store.list_reviews()? {
            match summary {
                Ok(summary) => readable.push(summary),
                Err(error) => {
                    damaged += 1;
                    tracing::warn!(event = "review.damaged", %error);
                }
            }
        }
        Ok((readable, damaged))
    }

    /// Opens the synthetic pull request that comes with Docket, building it the first time.
    pub fn open_demo(&mut self, now: UnixMillis) -> Result<()> {
        let repository = self.folder.join("demo").join("project-atlas.git");
        auth_regression::build(&repository)?;
        self.review_change(
            &NewReview {
                title: Title::new("Let updateProject change the description")
                    .map_err(|_| WorkspaceError::InvalidTitle)?,
                repository,
                target: auth_regression::BASE_BRANCH.to_owned(),
                head: auth_regression::HEAD_BRANCH.to_owned(),
            },
            now,
        )
    }

    /// Opens the review of a change, creating it if there is none yet.
    pub fn review_change(&mut self, new: &NewReview, now: UnixMillis) -> Result<()> {
        let repository = Repository::open(&new.repository)?;
        let identity = repository.reference().identity;
        let digest = ContentDigest::of_fields([identity.as_str(), &new.target, &new.head]);
        let id = ReviewId::from_digest("review", &digest);
        match self.open_review(&id, now) {
            Err(WorkspaceError::Store(StoreError::UnknownReview)) => {}
            opened => return opened,
        }
        let LoadedSnapshot { snapshot, sources } = timed("git.snapshot", || {
            repository.snapshot(&new.target, &new.head, now)
        })?;
        let review = ReviewRecord {
            id,
            title: new.title.clone(),
            repository_path: repository.root().to_owned(),
            target_ref: new.target.clone(),
            head_ref: new.head.clone(),
            status: ReviewStatus::Draft.after(ReviewEvent::InputsLocked)?,
            created_at: now,
            updated_at: now,
        };
        let audit = entry_about(AuditKind::ReviewOpened, &snapshot.head, now);
        self.store.create_review(&review, &snapshot, &audit)?;
        log(&review.id, &audit);
        self.close();
        let sources = Sources::Loaded(sources);
        self.open = Some(OpenReview {
            review,
            reading: Reading::start(&snapshot, &sources),
            snapshot,
            sources,
            runs: Vec::new(),
            active: None,
            decisions: Vec::new(),
            audit: vec![audit],
        });
        Ok(())
    }

    /// Opens a stored review: reads its source again, ends a run that a crash cut short, and
    /// notices whether the branch has moved.
    pub fn open_review(&mut self, id: &ReviewId, now: UnixMillis) -> Result<()> {
        let stored = self.store.load_review(id)?;
        self.close();
        let repository = Repository::open(&stored.review.repository_path);
        let sources = repository
            .as_ref()
            .ok()
            .and_then(|repository| {
                let (base, head) = (&stored.snapshot.base, &stored.snapshot.head);
                timed("git.snapshot", || {
                    repository.snapshot_between(base.clone(), head.clone(), now)
                })
                .ok()
            })
            // The commits' content can't differ, but the manifest could if Git's rename
            // detection did, and anchors are checked against the manifest.
            .filter(|loaded| loaded.snapshot.files == stored.snapshot.files)
            .map_or(Sources::Missing, |loaded| Sources::Loaded(loaded.sources));
        self.open = Some(OpenReview {
            review: stored.review,
            reading: Reading::start(&stored.snapshot, &sources),
            snapshot: stored.snapshot,
            sources,
            runs: stored.runs,
            active: None,
            decisions: stored.decisions,
            audit: stored.audit,
        });
        self.recover_interrupted_run(now)?;
        if let Ok(repository) = repository {
            self.notice_moved_head(&repository, now)?;
        }
        Ok(())
    }

    /// Closes the open review. A run in progress is recorded as interrupted when it is reopened.
    pub fn close(&mut self) {
        self.open = None;
    }

    fn opened(&mut self) -> Result<&mut OpenReview> {
        self.open.as_mut().ok_or(WorkspaceError::NothingOpen)
    }

    /// Applies a lifecycle event that changes nothing but the status.
    fn advance(&mut self, event: ReviewEvent, audit: AuditEntry) -> Result<()> {
        let open = self.open.as_mut().ok_or(WorkspaceError::NothingOpen)?;
        let status = open.review.status.after(event)?;
        self.store
            .set_review_status(&open.review.id, status, &audit)?;
        log(&open.review.id, &audit);
        open.review.status = status;
        open.audit.push(audit);
        Ok(())
    }

    fn recover_interrupted_run(&mut self, now: UnixMillis) -> Result<()> {
        let open = self.opened()?;
        let Some(position) = open
            .runs
            .iter()
            .position(|record| record.run.status == RunStatus::Running)
        else {
            return Ok(());
        };
        let Some(record) = open.runs.get(position).cloned() else {
            return Ok(());
        };
        let status = RunStatus::Failed {
            category: FailureCategory::Interrupted,
            message: message("Docket closed while this analysis was running.")?,
            retryable: true,
        };
        self.finish(&record, status, AuditKind::AnalysisInterrupted, now)?;
        // The finished record is at the end now.
        self.opened()?.runs.remove(position);
        Ok(())
    }

    fn notice_moved_head(&mut self, repository: &Repository, now: UnixMillis) -> Result<()> {
        let open = self.opened()?;
        // A deleted branch leaves the review as it is.
        let Ok(head) = repository.resolve_commit(&open.review.head_ref) else {
            return Ok(());
        };
        if head == open.snapshot.head
            || matches!(
                open.review.status,
                ReviewStatus::Stale | ReviewStatus::NeedsRebase
            )
        {
            return Ok(());
        }
        let (event, kind) = if repository.is_ancestor(&open.snapshot.base, &head)? {
            (ReviewEvent::HeadMoved, AuditKind::HeadMoved)
        } else {
            (ReviewEvent::BaseDiverged, AuditKind::BaseDiverged)
        };
        self.advance(event, entry_about(kind, &head, now))
    }

    /// Looks whether the branch of the open review has moved.
    pub fn check_for_updates(&mut self, now: UnixMillis) -> Result<()> {
        let repository = Repository::open(&self.opened()?.review.repository_path)?;
        self.notice_moved_head(&repository, now)
    }

    /// Moves an outdated review to the branch's current commit. Decisions stay; the older
    /// snapshot's runs no longer apply and are not shown.
    pub fn load_new_version(&mut self, now: UnixMillis) -> Result<()> {
        self.cancel_analysis(now)?;
        let open = self.open.as_mut().ok_or(WorkspaceError::NothingOpen)?;
        let status = open.review.status.after(ReviewEvent::InputsLocked)?;
        let repository = Repository::open(&open.review.repository_path)?;
        let LoadedSnapshot { snapshot, sources } = timed("git.snapshot", || {
            repository.snapshot(&open.review.target_ref, &open.review.head_ref, now)
        })?;
        let audit = entry_about(AuditKind::InputsLocked, &snapshot.head, now);
        self.store
            .replace_snapshot(&open.review.id, &snapshot, status, &audit)?;
        log(&open.review.id, &audit);
        open.review.status = status;
        open.snapshot = snapshot;
        open.sources = Sources::Loaded(sources);
        open.reading = Reading::start(&open.snapshot, &open.sources);
        open.runs.clear();
        open.audit.push(audit);
        Ok(())
    }

    pub fn start_analysis(&mut self, now: UnixMillis) -> Result<()> {
        if self.provider.sends_code_elsewhere() {
            return Err(WorkspaceError::ConsentNeeded);
        }
        let open = self.open.as_mut().ok_or(WorkspaceError::NothingOpen)?;
        let status = open.review.status.after(ReviewEvent::AnalysisStarted)?;
        let Sources::Loaded(sources) = &open.sources else {
            return Err(WorkspaceError::SourceMissing);
        };
        let review_id = open.review.id.clone();
        // The log only grows, so its length makes this unique within the review.
        let digest = ContentDigest::of_fields([
            review_id.as_str(),
            &open.audit.len().to_string(),
            &now.0.to_string(),
        ]);
        let run = AnalysisRun {
            id: RunId::from_digest("run", &digest),
            review_id: review_id.clone(),
            base: open.snapshot.base.clone(),
            head: open.snapshot.head.clone(),
            provider: None,
            status: RunStatus::Running,
            started_at: now,
            finished_at: None,
        };
        let audit = entry_about(AuditKind::AnalysisStarted, &run.id, now);
        self.store.start_run(&run, status, &audit)?;
        log(&review_id, &audit);
        let change = LoadedSnapshot {
            snapshot: open.snapshot.clone(),
            sources: sources.clone(),
        };
        let session = self.provider.start(
            AnalysisRequest {
                review_id: &review_id,
                run_id: &run.id,
                change: &change,
            },
            now,
        );
        open.active = Some(ActiveRun {
            intake: RunIntake::new(
                review_id,
                run.id.clone(),
                run.base.clone(),
                run.head.clone(),
            ),
            record: RunRecord {
                run,
                evidence: Vec::new(),
                findings: Vec::new(),
                surfaces: Vec::new(),
            },
            session,
            progress: None,
            heard_at: now,
            ending: None,
        });
        open.review.status = status;
        open.audit.push(audit);
        Ok(())
    }

    /// Stops the run at once, whether or not the provider reacts.
    pub fn cancel_analysis(&mut self, now: UnixMillis) -> Result<()> {
        match self.opened()?.active.take() {
            Some(active) => self.end(active, RunStatus::Cancelled, now),
            None => Ok(()),
        }
    }

    /// Takes in what other threads and the provider have sent. Returns whether anything changed.
    pub fn poll(&mut self, now: UnixMillis) -> Result<bool> {
        let read = self.open.as_mut().is_some_and(|open| open.reading.poll());
        Ok(self.poll_run(now)? || read)
    }

    fn poll_run(&mut self, now: UnixMillis) -> Result<bool> {
        let Some(open) = &mut self.open else {
            return Ok(false);
        };
        let Some(mut active) = open.active.take() else {
            return Ok(false);
        };
        if let Some(ending) = active.ending.clone() {
            if now < ending.retry_at {
                open.active = Some(active);
                return Ok(false);
            }
            self.end(active, ending.status, now)?;
            return Ok(true);
        }
        match self.listen(&mut active, now) {
            Ok((changed, None)) => {
                self.opened()?.active = Some(active);
                Ok(changed)
            }
            Ok((_, Some(status))) => {
                self.end(active, status, now)?;
                Ok(true)
            }
            // A message was taken in but not saved, so the rest of the run would have a hole.
            Err(error) => {
                let status = failure(
                    FailureCategory::Internal,
                    "Docket could not save what the provider sent.",
                )?;
                self.end(active, status, now)?;
                Err(error)
            }
        }
    }

    /// Takes in the messages that have arrived. Returns whether there were any, and how the run
    /// ended if it did.
    fn listen(
        &mut self,
        active: &mut ActiveRun,
        now: UnixMillis,
    ) -> Result<(bool, Option<RunStatus>)> {
        let events = active.session.poll(now);
        let changed = !events.is_empty();
        if changed {
            active.heard_at = now;
        }
        for event in events {
            let ending = match event {
                SessionEvent::Message(bytes) => self.take_in(active, &bytes, now)?,
                SessionEvent::Closed(category) => Some(failure(
                    category,
                    "The provider stopped before it finished.",
                )?),
            };
            if ending.is_some() {
                return Ok((true, ending));
            }
        }
        let too_late = if now.0 - active.heard_at.0 >= SILENCE_LIMIT {
            Some("The provider stopped answering.")
        } else if now.0 - active.record.run.started_at.0 >= RUN_LIMIT {
            Some("The analysis took too long.")
        } else {
            None
        };
        let ending = too_late
            .map(|text| failure(FailureCategory::Timeout, text))
            .transpose()?;
        Ok((changed, ending))
    }

    /// Stops the provider and ends the run. If that can't be saved, the run stays, so that
    /// [`Self::poll`] tries again.
    fn end(&mut self, mut active: ActiveRun, status: RunStatus, now: UnixMillis) -> Result<()> {
        active.session.cancel();
        let kind = match status {
            RunStatus::Completed { .. } => AuditKind::AnalysisCompleted,
            RunStatus::Cancelled => AuditKind::AnalysisCancelled,
            RunStatus::Failed { .. } | RunStatus::Running => AuditKind::AnalysisFailed,
        };
        let saved = self.finish(&active.record, status.clone(), kind, now);
        if saved.is_err()
            && let Some(open) = &mut self.open
        {
            // What the run itself came to counts, and not a later attempt to cancel it.
            let status = active.ending.take().map_or(status, |ending| ending.status);
            active.ending = Some(Ending {
                status,
                retry_at: UnixMillis(now.0.saturating_add(SAVE_RETRY_PAUSE)),
            });
            open.active = Some(active);
        }
        saved
    }

    /// Whether a run is in progress, so that [`Self::poll`] is worth calling.
    /// Whether the breakdown of the open review isn't there yet.
    pub fn is_reading(&self) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| matches!(open.reading, Reading::Underway(_)))
    }

    /// Waits for the breakdown, but no longer than `limit`.
    pub(crate) fn finish_reading(&mut self, limit: Duration) {
        if let Some(open) = &mut self.open {
            open.reading.wait(limit);
        }
    }

    pub fn is_analyzing(&self) -> bool {
        self.open.as_ref().is_some_and(|open| open.active.is_some())
    }

    /// Checks and stores one message. Returns the run's status if the message ends it.
    fn take_in(
        &mut self,
        active: &mut ActiveRun,
        message: &[u8],
        now: UnixMillis,
    ) -> Result<Option<RunStatus>> {
        let open = self.open.as_mut().ok_or(WorkspaceError::NothingOpen)?;
        let source = open
            .evidence_source()
            .ok_or(WorkspaceError::SourceMissing)?;
        let step = match active.intake.accept(message, &source, now) {
            Ok(step) => step,
            Err(violation) => {
                tracing::warn!(event = "provider.violation", %violation);
                return failure(
                    FailureCategory::Protocol,
                    &format!("The provider sent something Docket can't use: {violation}."),
                )
                .map(Some);
            }
        };
        let run_id = active.record.run.id.clone();
        let mut rejected = |open: &mut OpenReview, kind, reason: String| {
            let audit = entry_about(kind, &run_id, now);
            self.store.audit(&open.review.id, &audit)?;
            log(&open.review.id, &audit);
            tracing::warn!(event = kind.as_str(), run_id = run_id.as_str(), reason);
            open.audit.push(audit);
            Ok::<_, WorkspaceError>(())
        };
        match step {
            IntakeStep::Nothing => {}
            IntakeStep::Started(provider) => active.record.run.provider = Some(provider),
            IntakeStep::Progress(progress) => active.progress = Some(progress),
            IntakeStep::Evidence(evidence) => {
                self.store.add_evidence(&run_id, &evidence)?;
                active.record.evidence.push(evidence);
            }
            IntakeStep::EvidenceRejected(reason) => {
                rejected(open, AuditKind::EvidenceRejected, reason.to_string())?;
            }
            IntakeStep::Finding(finding) => {
                self.store.add_finding(&finding)?;
                active.record.findings.push(finding);
            }
            IntakeStep::Surface { id, document } => {
                let content = match document {
                    Ok(document) => SurfaceContent::Accepted { document },
                    Err(reason) => {
                        rejected(
                            open,
                            AuditKind::SurfaceRejected,
                            class_of(&reason).to_owned(),
                        )?;
                        SurfaceContent::Rejected {
                            reason: reason.to_string(),
                        }
                    }
                };
                let surface = StoredSurface { id, content };
                self.store.add_surface(&run_id, &surface)?;
                active.record.surfaces.push(surface);
            }
            IntakeStep::Finished(status) => return Ok(Some(status)),
        }
        Ok(None)
    }

    /// Ends a run and moves the review on accordingly.
    fn finish(
        &mut self,
        record: &RunRecord,
        status: RunStatus,
        kind: AuditKind,
        now: UnixMillis,
    ) -> Result<()> {
        let open = self.open.as_mut().ok_or(WorkspaceError::NothingOpen)?;
        let event = match status {
            RunStatus::Completed { .. } => ReviewEvent::AnalysisSucceeded,
            RunStatus::Cancelled => ReviewEvent::AnalysisCancelled,
            RunStatus::Failed { .. } | RunStatus::Running => ReviewEvent::AnalysisFailed,
        };
        // An outdated review stays outdated, however its run ends.
        let review_status = match open.review.status {
            status @ (ReviewStatus::Stale | ReviewStatus::NeedsRebase) => status,
            status => status.after(event)?,
        };
        let mut record = record.clone();
        record.run.status = status;
        record.run.finished_at = Some(now);
        let audit = entry_about(kind, &record.run.id, now);
        self.store.finish_run(
            &RunOutcome {
                run: record.run.clone(),
                review_status,
            },
            &audit,
        )?;
        log(&open.review.id, &audit);
        tracing::info!(
            event = "analysis.summary",
            run_id = record.run.id.as_str(),
            duration_ms = now.0 - record.run.started_at.0,
            evidence = record.evidence.len(),
            findings = record.findings.len(),
            panels = record.surfaces.len(),
        );
        open.review.status = review_status;
        open.runs.push(record);
        open.audit.push(audit);
        Ok(())
    }

    /// Records a decision or a note on a finding.
    pub fn decide(
        &mut self,
        finding_id: &FindingId,
        action: DecisionAction,
        rationale: Option<Prose>,
        now: UnixMillis,
    ) -> Result<()> {
        let open = self.open.as_mut().ok_or(WorkspaceError::NothingOpen)?;
        let finding = open
            .finding(finding_id)
            .ok_or(WorkspaceError::UnknownFinding)?;
        let status = open.review.status.after(ReviewEvent::DecisionRecorded)?;
        let digest = ContentDigest::of_fields([
            open.review.id.as_str(),
            &open.decisions.len().to_string(),
            finding_id.as_str(),
            &now.0.to_string(),
        ]);
        let decision = ReviewDecision {
            id: DecisionId::from_digest("decision", &digest),
            review_id: open.review.id.clone(),
            finding_id: finding_id.clone(),
            run_id: finding.run_id.clone(),
            finding_revision: finding.revision(),
            action,
            rationale,
            prior: open.disposition(finding_id),
            decided_at: now,
        };
        let kind = match action {
            DecisionAction::SetDisposition(_) => AuditKind::DecisionCommitted,
            DecisionAction::AddNote => AuditKind::NoteAdded,
        };
        let audit = entry_about(kind, &decision.id, now);
        self.store.add_decision(&decision, status, &audit)?;
        log(&open.review.id, &audit);
        open.review.status = status;
        open.decisions.push(decision);
        open.audit.push(audit);
        Ok(())
    }

    /// Notes that the reviewer looked at a prepared comment. Nothing is sent anywhere.
    pub fn record_comment_preview(
        &mut self,
        finding_id: &FindingId,
        now: UnixMillis,
    ) -> Result<()> {
        let open = self.open.as_mut().ok_or(WorkspaceError::NothingOpen)?;
        let audit = entry_about(AuditKind::CommentPreviewed, finding_id, now);
        self.store.audit(&open.review.id, &audit)?;
        log(&open.review.id, &audit);
        open.audit.push(audit);
        Ok(())
    }

    pub fn complete(&mut self, now: UnixMillis) -> Result<()> {
        self.advance(
            ReviewEvent::Completed,
            entry(AuditKind::ReviewCompleted, now),
        )
    }

    pub fn reopen(&mut self, now: UnixMillis) -> Result<()> {
        self.advance(ReviewEvent::Reopened, entry(AuditKind::ReviewReopened, now))
    }

    /// Deletes a review and its whole history from this machine.
    pub fn delete_review(&mut self, id: &ReviewId) -> Result<()> {
        if self.current().is_some_and(|open| open.review.id == *id) {
            self.close();
        }
        self.store.delete_review(id)?;
        tracing::info!(event = "review.delete", review_id = id.as_str());
        Ok(())
    }
}

fn message(text: &str) -> Result<Prose> {
    Prose::new(text).map_err(|_| WorkspaceError::InvalidTitle)
}

fn failure(category: FailureCategory, text: &str) -> Result<RunStatus> {
    Ok(RunStatus::Failed {
        category,
        message: message(text)?,
        retryable: true,
    })
}

/// A refused panel's problem without the names the provider chose, which could hold anything.
const fn class_of(error: &SurfaceError) -> &'static str {
    match error {
        SurfaceError::TooLarge
        | SurfaceError::TooManyComponents
        | SurfaceError::TooDeep
        | SurfaceError::TooManyReferences => "over a limit",
        SurfaceError::NotInCatalog | SurfaceError::BadShape => "not in the catalog",
        SurfaceError::DuplicateComponent(_)
        | SurfaceError::MissingComponent(_)
        | SurfaceError::ReusedComponent(_)
        | SurfaceError::UnusedComponent(_) => "not a tree",
        SurfaceError::UnknownEvidence(_) | SurfaceError::UnknownFinding(_) => "unknown reference",
    }
}
