//! The review lifecycle: which steps are possible from where.

use serde::{Deserialize, Serialize};

/// Where a review is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewStatus {
    /// Created, with no snapshot yet.
    Draft,
    /// A snapshot is fixed. The diff can be read; nothing has been analysed.
    InputsLocked,
    Analyzing,
    ReadyForReview,
    /// At least one decision has been made.
    Reviewing,
    Complete,
    Failed,
    Cancelled,
    /// The branch moved on. What is here describes an older head.
    Stale,
    /// The base is no longer an ancestor of the head.
    NeedsRebase,
}

impl ReviewStatus {
    pub const ALL: [Self; 10] = [
        Self::Draft,
        Self::InputsLocked,
        Self::Analyzing,
        Self::ReadyForReview,
        Self::Reviewing,
        Self::Complete,
        Self::Failed,
        Self::Cancelled,
        Self::Stale,
        Self::NeedsRebase,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::InputsLocked => "inputs-locked",
            Self::Analyzing => "analyzing",
            Self::ReadyForReview => "ready-for-review",
            Self::Reviewing => "reviewing",
            Self::Complete => "complete",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Stale => "stale",
            Self::NeedsRebase => "needs-rebase",
        }
    }
}

/// Something that happens to a review.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReviewEvent {
    /// A snapshot was taken, the first one or a newer one.
    InputsLocked,
    AnalysisStarted,
    AnalysisSucceeded,
    AnalysisFailed,
    AnalysisCancelled,
    DecisionRecorded,
    Completed,
    Reopened,
    /// The head now points at another commit.
    HeadMoved,
    /// The base stopped being an ancestor of the head.
    BaseDiverged,
}

impl ReviewEvent {
    pub const ALL: [Self; 10] = [
        Self::InputsLocked,
        Self::AnalysisStarted,
        Self::AnalysisSucceeded,
        Self::AnalysisFailed,
        Self::AnalysisCancelled,
        Self::DecisionRecorded,
        Self::Completed,
        Self::Reopened,
        Self::HeadMoved,
        Self::BaseDiverged,
    ];
}

/// The event can't happen in the review's current status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a review that is {} can't take the step {event:?}", from.as_str())]
pub struct InvalidTransition {
    pub from: ReviewStatus,
    pub event: ReviewEvent,
}

impl ReviewStatus {
    /// The status after `event`.
    pub const fn after(self, event: ReviewEvent) -> Result<Self, InvalidTransition> {
        use ReviewEvent as Event;
        let next = match (self, event) {
            (Self::Draft | Self::Stale | Self::NeedsRebase, Event::InputsLocked) => {
                Self::InputsLocked
            }
            (
                Self::InputsLocked
                | Self::ReadyForReview
                | Self::Reviewing
                | Self::Failed
                | Self::Cancelled,
                Event::AnalysisStarted,
            ) => Self::Analyzing,
            (Self::Analyzing, Event::AnalysisSucceeded) => Self::ReadyForReview,
            (Self::Analyzing, Event::AnalysisFailed) => Self::Failed,
            (Self::Analyzing, Event::AnalysisCancelled) => Self::Cancelled,
            // A failed or cancelled run leaves earlier findings on screen, so they stay decidable.
            (
                Self::ReadyForReview | Self::Reviewing | Self::Failed | Self::Cancelled,
                Event::DecisionRecorded,
            )
            | (Self::Complete, Event::Reopened) => Self::Reviewing,
            // A review by hand needs no analysis.
            (
                Self::InputsLocked
                | Self::ReadyForReview
                | Self::Reviewing
                | Self::Failed
                | Self::Cancelled,
                Event::Completed,
            ) => Self::Complete,
            (
                Self::InputsLocked
                | Self::Analyzing
                | Self::ReadyForReview
                | Self::Reviewing
                | Self::Complete
                | Self::Failed
                | Self::Cancelled
                | Self::Stale
                | Self::NeedsRebase,
                Event::HeadMoved,
            ) => Self::Stale,
            (
                Self::InputsLocked
                | Self::Analyzing
                | Self::ReadyForReview
                | Self::Reviewing
                | Self::Complete
                | Self::Failed
                | Self::Cancelled
                | Self::Stale
                | Self::NeedsRebase,
                Event::BaseDiverged,
            ) => Self::NeedsRebase,
            _ => return Err(InvalidTransition { from: self, event }),
        };
        Ok(next)
    }

    /// Whether `event` is possible now.
    pub const fn allows(self, event: ReviewEvent) -> bool {
        self.after(event).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use proptest::prelude::*;

    use super::{ReviewEvent, ReviewStatus};

    /// Every allowed step, so a change to the machine shows up in review.
    #[test]
    fn the_whole_machine() {
        let mut table = String::new();
        for status in ReviewStatus::ALL {
            for event in ReviewEvent::ALL {
                if let Ok(next) = status.after(event) {
                    writeln!(
                        table,
                        "{} --{event:?}--> {}",
                        status.as_str(),
                        next.as_str()
                    )
                    .expect("writes");
                }
            }
        }
        insta::assert_snapshot!(table);
    }

    #[test]
    fn outdated_reviews_take_no_decisions_until_inputs_are_locked_again() {
        for status in [ReviewStatus::Stale, ReviewStatus::NeedsRebase] {
            assert!(!status.allows(ReviewEvent::DecisionRecorded));
            assert!(!status.allows(ReviewEvent::AnalysisStarted));
            assert!(status.allows(ReviewEvent::InputsLocked));
        }
    }

    fn events() -> impl Strategy<Value = Vec<ReviewEvent>> {
        proptest::collection::vec(proptest::sample::select(ReviewEvent::ALL.to_vec()), 0..40)
    }

    proptest! {
        #[test]
        fn prop_no_sequence_gets_stuck(events in events()) {
            let mut status = ReviewStatus::Draft;
            for event in events {
                status = status.after(event).unwrap_or(status);
            }
            prop_assert!(ReviewEvent::ALL.into_iter().any(|event| status.allows(event)));
        }

        #[test]
        fn prop_analysis_ends_only_from_analyzing(events in events()) {
            let mut status = ReviewStatus::Draft;
            for event in events {
                let ends_analysis = matches!(
                    event,
                    ReviewEvent::AnalysisSucceeded
                        | ReviewEvent::AnalysisFailed
                        | ReviewEvent::AnalysisCancelled
                );
                if ends_analysis && status != ReviewStatus::Analyzing {
                    prop_assert!(!status.allows(event));
                }
                status = status.after(event).unwrap_or(status);
            }
        }
    }
}
