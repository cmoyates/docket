//! What the reviewer is looking at, and what each command does to it.

use std::path::Path;
use std::time::Duration;

use docket_analysis::AnalysisProvider;
use docket_domain::anchor::{LineRange, Side};
use docket_domain::decision::{DecisionAction, Disposition};
use docket_domain::id::{EvidenceId, FindingId, ReviewId};
use docket_domain::path::RepoPath;
use docket_domain::text::Prose;
use docket_domain::time::UnixMillis;
use docket_store::ReviewSummary;

use crate::kernel::{Workspace, WorkspaceError};
use crate::open_review::{NewReview, OpenReview};
use crate::screen::Notice;

/// Everything the reviewer can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Open the synthetic pull request.
    OpenDemo,
    ReviewChange(NewReview),
    OpenReview(ReviewId),
    /// Open the review that is selected in the inbox.
    OpenSelected,
    /// Open the review after the open one in the decision queue, or the one before it.
    OpenNextReview,
    OpenPreviousReview,
    CloseReview,
    /// Ask whether to delete the review that is selected in the inbox.
    AskToDelete,
    /// Delete the review that was asked about, with its decisions and history.
    ConfirmDelete,
    KeepReview,
    /// Move the selection: reviews in the inbox, findings in a review.
    SelectNext,
    SelectPrevious,
    ShowTab(ReviewTab),
    ShowBreakdown,
    /// Show the code of what is selected.
    ShowDiff,
    /// Move the selection through the items of the breakdown.
    SelectNextItem,
    SelectPreviousItem,
    /// Show the code of an item of the breakdown, by its position.
    OpenItem(usize),
    SelectFinding(FindingId),
    /// Show the first evidence of the selected finding in the diff.
    GoToFirstEvidence,
    GoToEvidence(EvidenceId),
    /// Show a changed file, by its position in the list.
    GoToFile(usize),
    StartAnalysis,
    CancelAnalysis,
    /// Judge the selected finding.
    Decide(Disposition),
    /// Attach a note to the selected finding.
    AddNote(String),
    PreviewComment,
    CloseComment,
    CheckForUpdates,
    LoadNewVersion,
    CompleteReview,
    ReopenReview,
    DismissNotice,
}

/// What the middle of a review shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReviewView {
    /// What changed, item by item.
    #[default]
    Breakdown,
    /// The lines behind it.
    Diff,
}

/// The panels beside the breakdown and the diff.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReviewTab {
    Summary,
    #[default]
    Findings,
    /// The generated view.
    Panel,
    Activity,
}

impl ReviewTab {
    pub const ALL: [Self; 4] = [Self::Summary, Self::Findings, Self::Panel, Self::Activity];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Summary => "Summary",
            Self::Findings => "Findings",
            Self::Panel => "Panel",
            Self::Activity => "Activity",
        }
    }
}

/// The place in the diff to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub path: RepoPath,
    pub side: Side,
    /// The cited lines, or `None` for the whole file.
    pub lines: Option<LineRange>,
}

/// The application's state, without a user interface.
#[derive(Debug)]
pub struct Model {
    pub(crate) workspace: Workspace,
    pub(crate) reviews: Vec<ReviewSummary>,
    pub(crate) damaged_reviews: usize,
    pub(crate) inbox_selection: usize,
    pub(crate) view: ReviewView,
    /// The selected item of the breakdown.
    pub(crate) selected_item: Option<usize>,
    pub(crate) tab: ReviewTab,
    pub(crate) selected_finding: Option<FindingId>,
    pub(crate) target: Option<Target>,
    /// Grows with every jump, so that a second jump to the same place is noticed too.
    pub(crate) target_revision: u64,
    pub(crate) comment_open: bool,
    pub(crate) notice: Option<Notice>,
    /// The review that the reviewer was asked about.
    pub(crate) deleting: Option<ReviewId>,
    problems: u32,
    now: UnixMillis,
}

impl Model {
    pub fn open(
        folder: &Path,
        provider: Box<dyn AnalysisProvider>,
        now: UnixMillis,
    ) -> Result<Self, WorkspaceError> {
        let mut model = Self {
            workspace: Workspace::open(folder, provider)?,
            reviews: Vec::new(),
            damaged_reviews: 0,
            inbox_selection: 0,
            view: ReviewView::default(),
            selected_item: None,
            tab: ReviewTab::default(),
            selected_finding: None,
            target: None,
            target_revision: 0,
            comment_open: false,
            notice: None,
            deleting: None,
            problems: 0,
            now,
        };
        model.reload_inbox()?;
        Ok(model)
    }

    pub const fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    pub(crate) const fn now(&self) -> UnixMillis {
        self.now
    }

    pub const fn view(&self) -> ReviewView {
        self.view
    }

    pub const fn selected_item(&self) -> Option<usize> {
        self.selected_item
    }

    /// Waits for the breakdown of the open review, for callers without a window to keep alive.
    pub fn finish_reading(&mut self) {
        self.workspace.finish_reading(Duration::from_secs(20));
    }

    pub const fn target(&self) -> Option<&Target> {
        self.target.as_ref()
    }

    pub const fn target_revision(&self) -> u64 {
        self.target_revision
    }

    /// Carries out `command`. A problem becomes a notice, and changes nothing else.
    pub fn dispatch(&mut self, command: Command) {
        if let Err(error) = self.carry_out(command) {
            self.report(&error);
        }
    }

    /// Lets time pass: takes in what the provider sent. Returns whether the screen changed.
    pub fn tick(&mut self, now: UnixMillis) -> bool {
        let minute = |time: UnixMillis| time.0.div_euclid(60_000);
        // The queue says how old each review is.
        let aged = minute(now) != minute(self.now);
        self.now = now;
        match self.workspace.poll(now) {
            Ok(changed) => {
                if changed {
                    self.keep_selection_valid();
                }
                changed || aged
            }
            Err(error) => {
                self.report(&error);
                true
            }
        }
    }

    fn report(&mut self, error: &WorkspaceError) {
        self.problems += 1;
        let reference = format!("P{}-{}", self.now.0, self.problems);
        tracing::error!(event = "problem", reference, %error);
        self.notice = Some(Notice {
            message: error.to_string(),
            reference,
        });
    }

    fn reload_inbox(&mut self) -> Result<(), WorkspaceError> {
        (self.reviews, self.damaged_reviews) = self.workspace.reviews()?;
        self.inbox_selection = self
            .inbox_selection
            .min(self.reviews.len().saturating_sub(1));
        Ok(())
    }

    /// Takes the open review, as it is now, into the list that was read from the store.
    fn remember_open(&mut self) {
        let Some(open) = self.workspace.current().map(OpenReview::summary) else {
            return;
        };
        let known = self
            .reviews
            .iter_mut()
            .find(|summary| summary.review.id == open.review.id);
        match known {
            Some(summary) => *summary = open,
            None => self.reviews.insert(0, open),
        }
    }

    fn open_review(&mut self, id: &ReviewId) -> Result<(), WorkspaceError> {
        let mut cancelled = Ok(());
        if let Some(open) = self.workspace.current() {
            if open.review.id == *id {
                return Ok(());
            }
            cancelled = self.workspace.cancel_analysis(self.now);
            self.remember_open();
        }
        self.workspace.open_review(id, self.now)?;
        self.enter_review();
        // As when a review is closed, this is no reason to keep the reviewer there.
        cancelled
    }

    /// Opens a neighbour of the open review in the decision queue.
    fn open_neighbour(&mut self, forward: bool) -> Result<(), WorkspaceError> {
        let ids: Vec<(ReviewId, bool)> = self
            .queue()
            .rows()
            .map(|row| (row.id.clone(), row.current))
            .collect();
        let neighbour = ids
            .iter()
            .position(|(_, current)| *current)
            .and_then(|position| {
                if forward {
                    position.checked_add(1)
                } else {
                    position.checked_sub(1)
                }
            })
            .and_then(|position| ids.get(position));
        match neighbour {
            Some((id, _)) => self.open_review(id),
            None => Ok(()),
        }
    }

    fn enter_review(&mut self) {
        self.remember_open();
        self.deleting = None;
        self.view = ReviewView::default();
        self.selected_item = None;
        self.tab = ReviewTab::default();
        self.selected_finding = None;
        self.target = None;
        self.comment_open = false;
        self.notice = None;
        self.keep_selection_valid();
    }

    fn finding_ids(&self) -> Vec<FindingId> {
        self.workspace
            .current()
            .and_then(|open| open.shown_run())
            .map_or_else(Vec::new, |run| {
                run.findings
                    .iter()
                    .map(|finding| finding.id.clone())
                    .collect()
            })
    }

    /// Selects the first finding when the selected one is gone or there was none.
    fn keep_selection_valid(&mut self) {
        let ids = self.finding_ids();
        if !self
            .selected_finding
            .as_ref()
            .is_some_and(|selected| ids.contains(selected))
        {
            self.selected_finding = ids.into_iter().next();
            self.comment_open = false;
            // The reviewer's own place in the breakdown stays.
            if self.selected_item.is_none() {
                self.selected_item = self
                    .workspace
                    .current()
                    .and_then(|open| open.item_of(open.finding(self.selected_finding.as_ref()?)?));
            }
        }
    }

    fn move_selection(&mut self, forward: bool) {
        let step = |position: usize, count: usize| {
            if forward {
                (position + 1).min(count.saturating_sub(1))
            } else {
                position.saturating_sub(1)
            }
        };
        if self.workspace.current().is_none() {
            // The question was about the review that was selected.
            self.deleting = None;
            self.inbox_selection = step(self.inbox_selection, self.reviews.len());
            return;
        }
        let ids = self.finding_ids();
        let position = ids
            .iter()
            .position(|id| Some(id) == self.selected_finding.as_ref());
        let next = position.map_or(0, |position| step(position, ids.len()));
        if let Some(id) = ids.into_iter().nth(next) {
            self.select_finding(id);
        }
    }

    fn select_finding(&mut self, id: FindingId) {
        self.tab = ReviewTab::Findings;
        self.comment_open = false;
        self.selected_item = self
            .workspace
            .current()
            .and_then(|open| open.item_of(open.finding(&id)?));
        self.selected_finding = Some(id);
        self.go_to_first_evidence();
    }

    fn select_item(&mut self, position: usize) {
        let Some(open) = self.workspace.current() else {
            return;
        };
        let Some(item) = open
            .reading
            .done()
            .and_then(|breakdown| breakdown.items.get(position))
        else {
            return;
        };
        let target = item.target().cloned();
        // The panel beside it shows what was found there.
        let finding = open
            .shown_run()
            .into_iter()
            .flat_map(|run| &run.findings)
            .find(|finding| open.item_of(finding) == Some(position))
            .map(|finding| finding.id.clone());
        if finding.is_some() && finding != self.selected_finding {
            self.selected_finding = finding;
            self.comment_open = false;
        }
        self.selected_item = Some(position);
        self.show(target);
    }

    fn move_item(&mut self, forward: bool) {
        let count = self
            .workspace
            .current()
            .and_then(|open| open.reading.done())
            .map_or(0, |breakdown| breakdown.items.len());
        let next = match self.selected_item {
            None => 0,
            Some(position) if forward => (position + 1).min(count.saturating_sub(1)),
            Some(position) => position.saturating_sub(1),
        };
        self.select_item(next);
    }

    fn show_diff(&mut self) {
        if self.view == ReviewView::Diff || self.target.is_none() {
            self.go_to_first_evidence();
        } else {
            // The same place again, because the diff wasn't on screen.
            self.target_revision += 1;
        }
        self.view = ReviewView::Diff;
    }

    fn go_to_first_evidence(&mut self) {
        let first = self.workspace.current().and_then(|open| {
            let finding = open.finding(self.selected_finding.as_ref()?)?;
            finding.evidence_ids.first().cloned()
        });
        if let Some(id) = first {
            self.go_to_evidence(&id);
        }
    }

    fn go_to_evidence(&mut self, id: &EvidenceId) {
        let target = self.workspace.current().and_then(|open| {
            let anchor = &open.evidence(id)?.anchor;
            Some(Target {
                path: anchor.path.clone(),
                side: anchor.side,
                lines: Some(anchor.lines),
            })
        });
        self.show(target);
    }

    fn go_to_file(&mut self, position: usize) {
        let target = self.workspace.current().and_then(|open| {
            let file = open.snapshot().files.get(position)?;
            let side = if file.new_path.is_some() {
                Side::New
            } else {
                Side::Old
            };
            Some(Target {
                path: file.path(side)?.clone(),
                side,
                lines: None,
            })
        });
        self.show(target);
        self.view = ReviewView::Diff;
    }

    fn show(&mut self, target: Option<Target>) {
        if target.is_some() {
            self.target = target;
            self.target_revision += 1;
        }
    }

    fn selected(&self) -> Result<FindingId, WorkspaceError> {
        self.selected_finding
            .clone()
            .ok_or(WorkspaceError::UnknownFinding)
    }

    fn close_review(&mut self) -> Result<(), WorkspaceError> {
        // A run whose end can't be saved is recorded as interrupted when the review is opened
        // again, so that is no reason to keep the reviewer here.
        let cancelled = self.workspace.cancel_analysis(self.now);
        self.workspace.close();
        self.notice = None;
        self.reload_inbox()?;
        cancelled
    }

    fn carry_out(&mut self, command: Command) -> Result<(), WorkspaceError> {
        let now = self.now;
        match command {
            Command::OpenDemo => {
                self.workspace.open_demo(now)?;
                self.enter_review();
            }
            Command::ReviewChange(change) => {
                self.workspace.review_change(&change, now)?;
                self.enter_review();
            }
            Command::OpenReview(id) => self.open_review(&id)?,
            Command::OpenNextReview => self.open_neighbour(true)?,
            Command::OpenPreviousReview => self.open_neighbour(false)?,
            Command::OpenSelected => {
                if let Some(summary) = self.reviews.get(self.inbox_selection) {
                    let id = summary.review.id.clone();
                    self.open_review(&id)?;
                }
            }
            Command::CloseReview => self.close_review()?,
            Command::AskToDelete => {
                self.deleting = self
                    .reviews
                    .get(self.inbox_selection)
                    .map(|summary| summary.review.id.clone());
            }
            Command::ConfirmDelete => {
                if let Some(id) = self.deleting.take() {
                    self.workspace.delete_review(&id)?;
                    self.reload_inbox()?;
                }
            }
            Command::KeepReview => self.deleting = None,
            Command::SelectNext => self.move_selection(true),
            Command::SelectPrevious => self.move_selection(false),
            Command::ShowTab(tab) => self.tab = tab,
            Command::SelectFinding(id) => self.select_finding(id),
            Command::ShowBreakdown => self.view = ReviewView::Breakdown,
            Command::ShowDiff => self.show_diff(),
            Command::SelectNextItem => self.move_item(true),
            Command::SelectPreviousItem => self.move_item(false),
            Command::OpenItem(position) => {
                self.select_item(position);
                self.view = ReviewView::Diff;
            }
            Command::GoToFirstEvidence => {
                self.go_to_first_evidence();
                self.view = ReviewView::Diff;
            }
            Command::GoToEvidence(id) => {
                self.go_to_evidence(&id);
                self.view = ReviewView::Diff;
            }
            Command::GoToFile(position) => self.go_to_file(position),
            Command::StartAnalysis => self.workspace.start_analysis(now)?,
            Command::CancelAnalysis => {
                self.workspace.cancel_analysis(now)?;
                self.keep_selection_valid();
            }
            Command::Decide(disposition) => {
                let id = self.selected()?;
                self.workspace.decide(
                    &id,
                    DecisionAction::SetDisposition(disposition),
                    None,
                    now,
                )?;
            }
            Command::AddNote(text) => {
                let id = self.selected()?;
                // An empty note is not a mistake worth a message.
                if !text.trim().is_empty() {
                    let note = Prose::new(text).map_err(|_| WorkspaceError::InvalidNote)?;
                    self.workspace
                        .decide(&id, DecisionAction::AddNote, Some(note), now)?;
                }
            }
            Command::PreviewComment => {
                let id = self.selected()?;
                self.workspace.record_comment_preview(&id, now)?;
                self.comment_open = true;
            }
            Command::CloseComment => self.comment_open = false,
            Command::CheckForUpdates => self.workspace.check_for_updates(now)?,
            Command::LoadNewVersion => {
                self.workspace.load_new_version(now)?;
                self.enter_review();
            }
            Command::CompleteReview => self.workspace.complete(now)?,
            Command::ReopenReview => self.workspace.reopen(now)?,
            Command::DismissNotice => self.notice = None,
        }
        Ok(())
    }
}
