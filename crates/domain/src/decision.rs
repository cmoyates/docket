//! Human decisions: an append-only log. A finding's disposition is computed from it, never stored.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::digest::ContentDigest;
use crate::id::{DecisionId, FindingId, ReviewId, RunId};
use crate::text::Prose;
use crate::time::UnixMillis;

/// What a reviewer currently thinks of a finding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Disposition {
    #[default]
    Undecided,
    Accepted,
    Rejected,
    NeedsInvestigation,
}

impl Disposition {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Undecided => "undecided",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::NeedsInvestigation => "needs-investigation",
        }
    }
}

/// What the reviewer did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "type", content = "disposition")]
pub enum DecisionAction {
    /// Judge the finding, or take a judgement back with [`Disposition::Undecided`].
    SetDisposition(Disposition),
    /// Write a note without changing the judgement.
    AddNote,
}

/// One entry of the log. Entries are never edited or removed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDecision {
    pub id: DecisionId,
    pub review_id: ReviewId,
    pub finding_id: FindingId,
    /// The run whose version of the finding was on screen.
    pub run_id: RunId,
    /// The wording that was judged (see [`crate::finding::Finding::revision`]).
    pub finding_revision: ContentDigest,
    pub action: DecisionAction,
    pub rationale: Option<Prose>,
    pub prior: Disposition,
    pub decided_at: UnixMillis,
}

/// The disposition that a finding's decisions, oldest first, add up to.
pub fn current_disposition<'a>(
    decisions: impl IntoIterator<Item = &'a ReviewDecision>,
) -> Disposition {
    decisions
        .into_iter()
        .filter_map(|decision| match decision.action {
            DecisionAction::SetDisposition(disposition) => Some(disposition),
            DecisionAction::AddNote => None,
        })
        .last()
        .unwrap_or_default()
}
