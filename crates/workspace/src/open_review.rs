//! One review while it is open: its snapshot, its source text, and the run in progress.

use std::collections::BTreeMap;
use std::path::PathBuf;

use docket_analysis::{ProviderSession, RunIntake};
use docket_domain::decision::{Disposition, ReviewDecision, current_disposition};
use docket_domain::evidence::Evidence;
use docket_domain::finding::Finding;
use docket_domain::id::{EvidenceId, FindingId};
use docket_domain::path::ObjectId;
use docket_domain::protocol::Progress;
use docket_domain::run::RunStatus;
use docket_domain::snapshot::ReviewSnapshot;
use docket_domain::source::SourceText;
use docket_domain::text::Title;
use docket_domain::time::UnixMillis;
use docket_evidence::EvidenceSource;
use docket_store::{AuditEntry, ReviewRecord, ReviewSummary, RunRecord};

use crate::breakdown::Reading;

/// What to review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewReview {
    pub title: Title,
    pub repository: PathBuf,
    /// The branch the change is meant for.
    pub target: String,
    /// The branch or commit that holds the change.
    pub head: String,
}

/// Whether the source text can be shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sources {
    Loaded(BTreeMap<ObjectId, SourceText>),
    /// The repository or its commits are gone. Findings and decisions still stand.
    Missing,
}

/// A run in progress.
#[derive(Debug)]
pub(crate) struct ActiveRun {
    pub(crate) record: RunRecord,
    pub(crate) intake: RunIntake,
    pub(crate) session: Box<dyn ProviderSession>,
    pub(crate) progress: Option<Progress>,
    /// When the provider last said something.
    pub(crate) heard_at: UnixMillis,
    /// How the run ended, until the store has it.
    pub(crate) ending: Option<Ending>,
}

/// The end of a run that could not be saved yet.
#[derive(Clone, Debug)]
pub(crate) struct Ending {
    pub(crate) status: RunStatus,
    /// When to try to save it again.
    pub(crate) retry_at: UnixMillis,
}

/// An open review.
#[derive(Debug)]
pub struct OpenReview {
    pub(crate) review: ReviewRecord,
    pub(crate) snapshot: ReviewSnapshot,
    pub(crate) sources: Sources,
    /// What the snapshot changes, item by item.
    pub(crate) reading: Reading,
    /// Finished runs over this snapshot, oldest first.
    pub(crate) runs: Vec<RunRecord>,
    pub(crate) active: Option<ActiveRun>,
    pub(crate) decisions: Vec<ReviewDecision>,
    pub(crate) audit: Vec<AuditEntry>,
}

impl OpenReview {
    pub const fn review(&self) -> &ReviewRecord {
        &self.review
    }

    pub const fn snapshot(&self) -> &ReviewSnapshot {
        &self.snapshot
    }

    pub const fn sources(&self) -> &Sources {
        &self.sources
    }

    pub fn decisions(&self) -> &[ReviewDecision] {
        &self.decisions
    }

    pub fn audit(&self) -> &[AuditEntry] {
        &self.audit
    }

    /// The run in progress, with what it has produced so far.
    pub fn active_run(&self) -> Option<&RunRecord> {
        self.active.as_ref().map(|active| &active.record)
    }

    /// The run whose results are on screen: the last one that completed, so that starting,
    /// cancelling or failing another never takes results away. Without one, the latest there is.
    pub fn shown_run(&self) -> Option<&RunRecord> {
        self.runs
            .iter()
            .rev()
            .find(|record| matches!(record.run.status, RunStatus::Completed { .. }))
            .or_else(|| self.active_run())
            .or_else(|| self.runs.last())
    }

    /// What the inbox and the queue say about the review, as it is now.
    pub(crate) fn summary(&self) -> ReviewSummary {
        let mut summary =
            ReviewSummary::new(&self.review, &self.snapshot, &self.runs, &self.decisions);
        // The store notes the time of each change. The record here is as it was opened.
        if let Some(last) = self.audit.last() {
            summary.review.updated_at = summary.review.updated_at.max(last.recorded_at);
        }
        summary
    }

    pub fn finding(&self, id: &FindingId) -> Option<&Finding> {
        self.shown_run()?
            .findings
            .iter()
            .find(|finding| finding.id == *id)
    }

    pub fn evidence(&self, id: &EvidenceId) -> Option<&Evidence> {
        self.shown_run()?
            .evidence
            .iter()
            .find(|evidence| evidence.id == *id)
    }

    /// The item of the breakdown that a finding is about: the first that its evidence touches.
    pub(crate) fn item_of(&self, finding: &Finding) -> Option<usize> {
        let breakdown = self.reading.done()?;
        finding.evidence_ids.iter().find_map(|id| {
            let anchor = &self.evidence(id)?.anchor;
            breakdown.item_at(anchor.side, &anchor.path, anchor.lines)
        })
    }

    /// The decisions on one finding, oldest first.
    pub fn decisions_on<'a>(
        &'a self,
        id: &'a FindingId,
    ) -> impl DoubleEndedIterator<Item = &'a ReviewDecision> {
        self.decisions
            .iter()
            .filter(move |decision| decision.finding_id == *id)
    }

    pub fn disposition(&self, id: &FindingId) -> Disposition {
        current_disposition(self.decisions_on(id))
    }

    /// The exact lines a piece of evidence was taken from.
    pub fn excerpt(&self, evidence: &Evidence) -> Option<String> {
        self.evidence_source()?.excerpt(evidence)
    }

    pub(crate) const fn evidence_source(&self) -> Option<EvidenceSource<'_>> {
        match &self.sources {
            Sources::Loaded(texts) => Some(EvidenceSource {
                snapshot: &self.snapshot,
                texts,
            }),
            Sources::Missing => None,
        }
    }
}
