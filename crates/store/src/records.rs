//! What the store takes and gives back.

use std::collections::BTreeMap;
use std::path::PathBuf;

use docket_domain::decision::{Disposition, ReviewDecision, current_disposition};
use docket_domain::evidence::Evidence;
use docket_domain::finding::{Finding, Severity};
use docket_domain::id::{EvidenceId, FindingId, ReviewId, SurfaceId};
use docket_domain::review::ReviewStatus;
use docket_domain::run::{AnalysisRun, RunStatus};
use docket_domain::snapshot::ReviewSnapshot;
use docket_domain::text::Title;
use docket_domain::time::UnixMillis;
use docket_surfaces::SurfaceDocument;
use serde::{Deserialize, Serialize};

/// A review's own row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewRecord {
    pub id: ReviewId,
    pub title: Title,
    /// Where the repository is on this machine. Private: never logged.
    pub repository_path: PathBuf,
    /// The branch the change targets, as the reviewer named it.
    pub target_ref: String,
    pub head_ref: String,
    pub status: ReviewStatus,
    pub created_at: UnixMillis,
    pub updated_at: UnixMillis,
}

/// What the inbox lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewSummary {
    pub review: ReviewRecord,
    pub repository_name: String,
    pub changed_files: usize,
    /// How severe each finding of the latest completed run is that nobody has decided on, the
    /// most severe first.
    pub undecided_findings: Vec<Severity>,
}

impl ReviewSummary {
    #[must_use]
    pub fn new(
        review: &ReviewRecord,
        snapshot: &ReviewSnapshot,
        runs: &[RunRecord],
        decisions: &[ReviewDecision],
    ) -> Self {
        let latest = runs
            .iter()
            .rev()
            .find(|record| matches!(record.run.status, RunStatus::Completed { .. }));
        let findings: BTreeMap<&FindingId, Severity> = latest
            .iter()
            .flat_map(|record| &record.findings)
            .map(|finding| (&finding.id, finding.severity))
            .collect();
        let mut undecided: Vec<Severity> = findings
            .into_iter()
            .filter(|(id, _)| {
                let about = decisions
                    .iter()
                    .filter(|decision| decision.finding_id == **id);
                current_disposition(about) == Disposition::Undecided
            })
            .map(|(_, severity)| severity)
            .collect();
        undecided.sort_unstable_by(|left, right| right.cmp(left));
        Self {
            review: review.clone(),
            repository_name: snapshot.repository.display_name.to_string(),
            changed_files: snapshot.files.len(),
            undecided_findings: undecided,
        }
    }
}

/// What came of one proposed panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "state")]
pub enum SurfaceContent {
    Accepted {
        document: SurfaceDocument<EvidenceId, FindingId>,
    },
    /// The panel was refused, for this reason. Its content is not kept.
    Rejected { reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredSurface {
    pub id: SurfaceId,
    pub content: SurfaceContent,
}

/// One run and everything Docket accepted from it, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRecord {
    pub run: AnalysisRun,
    pub evidence: Vec<Evidence>,
    pub findings: Vec<Finding>,
    pub surfaces: Vec<StoredSurface>,
}

/// How a run ended, with the review status that follows from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunOutcome {
    pub run: AnalysisRun,
    pub review_status: ReviewStatus,
}

/// What happened, for the audit log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AuditKind {
    ReviewOpened,
    InputsLocked,
    AnalysisStarted,
    AnalysisCompleted,
    AnalysisFailed,
    AnalysisCancelled,
    AnalysisInterrupted,
    EvidenceRejected,
    SurfaceRejected,
    DecisionCommitted,
    NoteAdded,
    CommentPreviewed,
    ReviewCompleted,
    ReviewReopened,
    HeadMoved,
    BaseDiverged,
}

impl AuditKind {
    pub(crate) const ALL: [Self; 16] = [
        Self::ReviewOpened,
        Self::InputsLocked,
        Self::AnalysisStarted,
        Self::AnalysisCompleted,
        Self::AnalysisFailed,
        Self::AnalysisCancelled,
        Self::AnalysisInterrupted,
        Self::EvidenceRejected,
        Self::SurfaceRejected,
        Self::DecisionCommitted,
        Self::NoteAdded,
        Self::CommentPreviewed,
        Self::ReviewCompleted,
        Self::ReviewReopened,
        Self::HeadMoved,
        Self::BaseDiverged,
    ];

    /// The event's name, also used in logs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReviewOpened => "review.open",
            Self::InputsLocked => "review.lock-inputs",
            Self::AnalysisStarted => "analysis.start",
            Self::AnalysisCompleted => "analysis.complete",
            Self::AnalysisFailed => "analysis.fail",
            Self::AnalysisCancelled => "analysis.cancel",
            Self::AnalysisInterrupted => "analysis.interrupt",
            Self::EvidenceRejected => "evidence.reject",
            Self::SurfaceRejected => "surface.reject",
            Self::DecisionCommitted => "decision.commit",
            Self::NoteAdded => "decision.note",
            Self::CommentPreviewed => "comment.preview",
            Self::ReviewCompleted => "review.complete",
            Self::ReviewReopened => "review.reopen",
            Self::HeadMoved => "review.head-moved",
            Self::BaseDiverged => "review.base-diverged",
        }
    }
}

/// One audit event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEntry {
    pub kind: AuditKind,
    /// An identifier or a count. Never source text, a path or a title.
    pub subject: Option<String>,
    pub recorded_at: UnixMillis,
}

/// A whole review, as after a restart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredReview {
    pub review: ReviewRecord,
    pub snapshot: ReviewSnapshot,
    /// Runs over the current snapshot, oldest first.
    pub runs: Vec<RunRecord>,
    /// Every decision in the review, over all its snapshots, oldest first.
    pub decisions: Vec<ReviewDecision>,
    pub audit: Vec<AuditEntry>,
}
