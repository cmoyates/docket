//! The decision queue: every review, by what it needs from the reviewer.

use std::cmp::Reverse;

use docket_domain::finding::Severity;
use docket_domain::id::ReviewId;
use docket_domain::review::ReviewStatus;
use docket_domain::time::UnixMillis;
use docket_store::ReviewSummary;

use crate::model::Model;
use crate::open_review::OpenReview;
use crate::screen::{shown, status_label};

/// Everything the queue shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queue {
    /// The sections that have reviews.
    pub sections: Vec<(QueueSection, Vec<QueueRow>)>,
    /// How many findings wait for a decision, in all reviews that aren't completed.
    pub undecided: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum QueueSection {
    /// Findings wait for a decision.
    ToDecide,
    /// Nothing does, or not yet.
    InProgress,
    Completed,
}

impl QueueSection {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ToDecide => "To decide",
            Self::InProgress => "In progress",
            Self::Completed => "Completed",
        }
    }

    fn of(summary: &ReviewSummary) -> Self {
        match summary.review.status {
            ReviewStatus::Complete => Self::Completed,
            _ if summary.undecided_findings.is_empty() => Self::InProgress,
            _ => Self::ToDecide,
        }
    }
}

/// One review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueRow {
    pub id: ReviewId,
    pub repository: String,
    pub title: String,
    /// How long ago something happened to it, or its status when that is unusual for a review
    /// with findings to decide.
    pub aside: String,
    /// How many findings of each severity wait for a decision, the most severe first.
    pub undecided: Vec<(Severity, usize)>,
    /// Where the review stands, when no finding waits.
    pub note: Option<&'static str>,
    /// It is the open one.
    pub current: bool,
}

impl Queue {
    /// Every review, in the order of the queue.
    pub fn rows(&self) -> impl Iterator<Item = &QueueRow> {
        self.sections.iter().flat_map(|(_, rows)| rows)
    }

    /// In each section the newest review comes first. A decision doesn't change that order, so
    /// nothing moves under the reviewer's pointer until a review changes section.
    fn new(mut summaries: Vec<ReviewSummary>, current: Option<&ReviewId>, now: UnixMillis) -> Self {
        summaries.sort_by_cached_key(|summary| {
            (
                QueueSection::of(summary),
                Reverse(summary.review.created_at),
                summary.review.id.clone(),
            )
        });
        let mut queue = Self::default();
        for summary in &summaries {
            let section = QueueSection::of(summary);
            if section == QueueSection::ToDecide {
                queue.undecided += summary.undecided_findings.len();
            }
            let row = row(summary, section, current, now);
            match queue.sections.last_mut() {
                Some((last, rows)) if *last == section => rows.push(row),
                _ => queue.sections.push((section, vec![row])),
            }
        }
        queue
    }
}

fn row(
    summary: &ReviewSummary,
    section: QueueSection,
    current: Option<&ReviewId>,
    now: UnixMillis,
) -> QueueRow {
    let status = summary.review.status;
    let usual = matches!(
        status,
        ReviewStatus::ReadyForReview | ReviewStatus::Reviewing | ReviewStatus::Complete
    );
    let age = age(summary.review.updated_at, now);
    let (aside, note) = match section {
        QueueSection::ToDecide if !usual => (status_label(status).to_owned(), None),
        QueueSection::ToDecide | QueueSection::Completed => (age, None),
        QueueSection::InProgress if usual => (age, Some("Nothing left to decide")),
        QueueSection::InProgress => (age, Some(status_label(status))),
    };
    let mut undecided: Vec<(Severity, usize)> = Vec::new();
    if section == QueueSection::ToDecide {
        for severity in &summary.undecided_findings {
            match undecided.last_mut() {
                Some((last, count)) if last == severity => *count += 1,
                _ => undecided.push((*severity, 1)),
            }
        }
    }
    QueueRow {
        id: summary.review.id.clone(),
        repository: shown(&summary.repository_name),
        title: shown(summary.review.title.as_str()),
        aside,
        undecided,
        note,
        current: Some(&summary.review.id) == current,
    }
}

/// The time from `then` to `now`, in its largest unit.
fn age(then: UnixMillis, now: UnixMillis) -> String {
    let minutes = now.0.saturating_sub(then.0) / 60_000;
    match minutes {
        ..1 => "now".to_owned(),
        1..60 => format!("{minutes}m"),
        60..1_440 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1_440),
    }
}

impl Model {
    /// The decision queue, with the open review as it is now.
    pub fn queue(&self) -> Queue {
        let open = self.workspace.current().map(OpenReview::summary);
        let current = open.as_ref().map(|summary| summary.review.id.clone());
        let mut summaries: Vec<ReviewSummary> = self
            .reviews
            .iter()
            .filter(|summary| Some(&summary.review.id) != current.as_ref())
            .cloned()
            .collect();
        summaries.extend(open);
        Queue::new(summaries, current.as_ref(), self.now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_are_short_and_never_negative() {
        for (minutes, words) in [
            (-5, "now"),
            (0, "now"),
            (1, "1m"),
            (59, "59m"),
            (60, "1h"),
            (1_439, "23h"),
            (1_440, "1d"),
            (600_000, "416d"),
        ] {
            assert_eq!(age(UnixMillis(0), UnixMillis(minutes * 60_000)), words);
        }
    }
}
