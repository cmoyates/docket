//! The host's state, its clock and its keys.

use std::cell::Cell;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use docket_analysis::{
    AnalysisProvider, LocalProvider, MockProvider, SidecarLimits, SidecarProvider,
};
use docket_domain::decision::Disposition;
use docket_domain::id::ReviewId;
use docket_domain::time::UnixMillis;
use docket_workspace::{Command, Model, PaletteAction, Queue, ReviewTab, ReviewView, Screen};
use rune::{App, AppSpec, Key, KeyEvent, TextEdit, Tx};

use crate::columns::Columns;
use crate::diff::ReviewDiff;
use crate::options::{First, Options, orchestrator_command};
use crate::palette::Palette;
use crate::view;

/// The pause between the mock provider's events, in milliseconds.
const MOCK_PACE: i64 = 120;
/// How often a run in progress is polled.
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// How often the ages in the decision queue are brought up to date.
const AGING_INTERVAL: Duration = Duration::from_secs(60);
/// The window at first.
const SIZE: (f32, f32) = (1440.0, 860.0);

/// The element that holds the note field.
pub(crate) const NOTE_FIELD: &str = "note-field";
/// The element that scrolls the breakdown.
pub(crate) const BREAKDOWN: &str = "breakdown";

/// The element that scrolls the decision queue.
pub(crate) const QUEUE: &str = "queue";

/// The element that shows a review in the decision queue.
pub(crate) fn review_key(id: &ReviewId) -> String {
    format!("queue/{id}")
}

/// The element that shows an item of the breakdown.
pub(crate) fn item_key(position: usize) -> String {
    format!("breakdown/item-{position}")
}

/// The element that holds an item and what was found there.
pub(crate) fn card_key(position: usize) -> String {
    format!("breakdown/card-{position}")
}

/// What the shortcuts apply to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Inbox,
    Breakdown,
    Diff,
}

/// Everything the window owns.
pub struct HostState {
    /// The application, or why it can't start.
    pub(crate) docket: Result<Model, String>,
    pub(crate) diff: ReviewDiff,
    pub(crate) note: TextEdit,
    /// The command palette, while it is open.
    pub(crate) palette: Option<Palette>,
    /// Whether the reviewer asked to see the decision queue, or to hide it.
    queue_wish: Option<bool>,
    /// How wide the window was when it was last drawn. Only the view is told.
    pub(crate) width: Cell<f32>,
    /// `None` follows the system.
    pub(crate) dark: Option<bool>,
    /// Whether to wait for other threads, because the clock doesn't.
    headless: bool,
    /// The wall clock when the window's own clock read zero.
    started_at: UnixMillis,
    /// The review that was open last.
    followed_review: Option<ReviewId>,
    /// The last jump the diff has made.
    followed: u64,
    /// The item that the breakdown has scrolled to, while it is on screen.
    followed_item: Option<usize>,
}

impl std::fmt::Debug for HostState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HostState")
            .field("docket", &self.docket)
            .finish_non_exhaustive()
    }
}

impl HostState {
    #[must_use]
    pub fn new(options: Options) -> Self {
        let started_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|since| i64::try_from(since.as_millis()).ok())
            .map_or_else(UnixMillis::default, UnixMillis);
        let provider: Box<dyn AnalysisProvider> = match &options.orchestrator {
            Some(file) => Box::new(SidecarProvider::new(
                orchestrator_command(file),
                SidecarLimits::default(),
            )),
            None => Box::new(LocalProvider {
                demo: MockProvider::new(options.mock, MOCK_PACE),
            }),
        };
        let docket = Model::open(&options.data_folder, provider, started_at)
            .map(|mut model| {
                match options.first {
                    Some(First::Demo) => model.dispatch(Command::OpenDemo),
                    Some(First::Change(change)) => {
                        model.dispatch(Command::ReviewChange(change));
                    }
                    None => {}
                }
                model
            })
            .map_err(|error| {
                tracing::error!(event = "app.start-failed", %error);
                error.to_string()
            });
        let mut state = Self {
            docket,
            diff: ReviewDiff::default(),
            note: TextEdit::default(),
            palette: None,
            queue_wish: None,
            width: Cell::new(SIZE.0),
            dark: options.dark,
            headless: options.headless,
            started_at,
            followed_review: None,
            followed: 0,
            followed_item: None,
        };
        if state.headless {
            state.finish_reading();
        }
        state.follow_model();
        state
    }

    pub(crate) fn dispatch(&mut self, command: Command) {
        if let Ok(model) = &mut self.docket {
            model.dispatch(command);
        }
    }

    pub(crate) fn add_note(&mut self) {
        let note = std::mem::take(&mut self.note.text);
        self.note.clear();
        self.dispatch(Command::AddNote(note));
    }

    /// What is on screen, or why there is nothing to show.
    pub fn screen(&self) -> Result<Screen, &str> {
        self.docket
            .as_ref()
            .map(Model::screen)
            .map_err(String::as_str)
    }

    /// The decision queue. It is empty when there is nothing to show.
    #[must_use]
    pub fn queue(&self) -> Queue {
        self.docket.as_ref().map_or_default(Model::queue)
    }

    /// The file and lines the diff has marked.
    #[must_use]
    pub fn marked_lines(&self) -> Option<(&str, u32, u32)> {
        self.diff.marked()
    }

    #[must_use]
    pub fn is_analyzing(&self) -> bool {
        self.docket
            .as_ref()
            .is_ok_and(|model| model.workspace().is_analyzing())
    }

    /// Waits until the open review is broken down. A window never does; tests and scenes do.
    pub fn finish_reading(&mut self) {
        if let Ok(model) = &mut self.docket {
            model.finish_reading();
        }
    }

    fn place(&self) -> Place {
        match &self.docket {
            Ok(model) if model.workspace().current().is_some() => match model.view() {
                ReviewView::Breakdown => Place::Breakdown,
                ReviewView::Diff => Place::Diff,
            },
            _ => Place::Inbox,
        }
    }

    /// The columns beside the middle of the window.
    pub(crate) fn columns(&self) -> Columns {
        Columns::fit(self.width.get(), self.place(), self.queue_wish)
    }

    pub(crate) fn toggle_queue(&mut self) {
        self.queue_wish = Some(!self.columns().queue);
    }

    /// When another review is open than before, nothing of the last one stays.
    fn follow_review(&mut self, tx: &mut Tx) -> bool {
        let current = self
            .docket
            .as_ref()
            .ok()
            .and_then(|model| model.workspace().current())
            .map(|open| open.review().id.clone());
        let Some(id) = current else {
            return false;
        };
        if self.followed_review.as_ref() == Some(&id) {
            return false;
        }
        if self.followed_review.is_some() {
            // It was about a finding of the other review.
            self.note.text.clear();
            self.note.clear();
            self.followed_item = None;
            tx.scroll_to_y(BREAKDOWN, 0.0);
        }
        if self.columns().queue {
            tx.scroll_into_view_in(QUEUE, review_key(&id));
        }
        self.followed_review = Some(id);
        true
    }

    fn follow_model(&mut self) -> bool {
        self.docket
            .as_ref()
            .is_ok_and(|model| self.diff.follow(model.workspace().current()))
    }

    /// Lets the application catch up with the clock, and the diff with the application.
    fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        if self.headless {
            self.finish_reading();
        }
        let moved = self.follow_review(tx);
        let Ok(model) = &mut self.docket else {
            return false;
        };
        let elapsed = Duration::try_from_secs_f64(clock).unwrap_or_default();
        let elapsed = i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX);
        let mut changed = model.tick(UnixMillis(self.started_at.0.saturating_add(elapsed)));
        changed |= moved;
        if model.workspace().is_analyzing() || model.workspace().is_reading() {
            tx.wake_after(POLL_INTERVAL);
        } else {
            tx.wake_after(AGING_INTERVAL);
        }
        let item = model
            .selected_item()
            .filter(|_| model.view() == ReviewView::Breakdown);
        if item != self.followed_item {
            self.followed_item = item;
            if let Some(position) = item {
                tx.scroll_into_view_in(BREAKDOWN, card_key(position));
                changed = true;
            }
        }
        changed |= self.follow_model();
        if let Ok(model) = &self.docket
            // Only a diff that is on screen can scroll.
            && model.view() == ReviewView::Diff
            && model.target_revision() != self.followed
            && let (Some(target), Some(open)) = (model.target(), model.workspace().current())
        {
            self.followed = model.target_revision();
            self.diff.go_to(target, open.snapshot(), tx);
            changed = true;
        }
        changed
    }

    /// Runs the demo up to `milliseconds` into its analysis, for a scene.
    fn analyze_demo(&mut self, milliseconds: i64) {
        self.dispatch(Command::OpenDemo);
        self.dispatch(Command::StartAnalysis);
        let until = UnixMillis(self.started_at.0 + milliseconds);
        if let Ok(model) = &mut self.docket {
            model.tick(until);
            model.finish_reading();
        }
        self.follow_model();
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.palette.is_some()
            || tx.text_focused()
            || event.mods.alt
            || event.mods.cmd
            || event.mods.ctrl
        {
            return false;
        }
        let place = self.place();
        let comment_open =
            matches!(self.screen(), Ok(Screen::Review(review)) if review.comment.is_some());
        let Some(command) = command_for(&event.key, place, comment_open) else {
            return match &event.key {
                Key::Text(text) if place != Place::Inbox && text == "n" => {
                    self.write_note(tx);
                    true
                }
                Key::Text(text) if place == Place::Diff && text == "v" => {
                    self.diff.toggle_split();
                    true
                }
                Key::Text(text) if text == "q" => {
                    self.toggle_queue();
                    true
                }
                _ => place == Place::Diff && self.diff.key(event, tx),
            };
        };
        self.dispatch(command);
        true
    }
}

/// The keyboard shortcuts, as `docs/docket/keyboard.md` lists them.
fn command_for(key: &Key, place: Place, comment_open: bool) -> Option<Command> {
    let in_review = place != Place::Inbox;
    let command = match key {
        Key::Text(text) => match (text.as_str(), in_review) {
            ("j", _) => Command::SelectNext,
            ("k", _) => Command::SelectPrevious,
            ("J", true) => Command::OpenNextReview,
            ("K", true) => Command::OpenPreviousReview,
            ("d", false) => Command::OpenDemo,
            ("x", false) => Command::AskToDelete,
            ("a", true) => Command::Decide(Disposition::Accepted),
            ("r", true) => Command::Decide(Disposition::Rejected),
            ("i", true) => Command::Decide(Disposition::NeedsInvestigation),
            ("u", true) => Command::Decide(Disposition::Undecided),
            ("c", true) if comment_open => Command::CloseComment,
            ("c", true) => Command::PreviewComment,
            ("s", true) => Command::StartAnalysis,
            ("b", true) => Command::ShowBreakdown,
            ("1", true) => Command::ShowTab(ReviewTab::Summary),
            ("2", true) => Command::ShowTab(ReviewTab::Findings),
            ("3", true) => Command::ShowTab(ReviewTab::Panel),
            ("4", true) => Command::ShowTab(ReviewTab::Activity),
            _ => return None,
        },
        Key::Down if !in_review => Command::SelectNext,
        Key::Up if !in_review => Command::SelectPrevious,
        Key::Down if place == Place::Breakdown => Command::SelectNextItem,
        Key::Up if place == Place::Breakdown => Command::SelectPreviousItem,
        Key::Enter if in_review => Command::ShowDiff,
        Key::Enter => Command::OpenSelected,
        Key::Escape if !in_review => Command::KeepReview,
        Key::Escape if comment_open => Command::CloseComment,
        Key::Escape if place == Place::Diff => Command::ShowBreakdown,
        Key::Escape => Command::CloseReview,
        _ => return None,
    };
    Some(command)
}

/// The key that does the same as `action` where the palette offers it.
pub(crate) const fn shortcut_for(action: &PaletteAction) -> Option<&'static str> {
    let command = match action {
        PaletteAction::Run(command) => command,
        PaletteAction::WriteNote => return Some("n"),
        PaletteAction::ToggleSplit => return Some("v"),
        PaletteAction::ToggleQueue => return Some("q"),
    };
    Some(match command {
        Command::OpenDemo => "d",
        Command::AskToDelete => "x",
        Command::StartAnalysis => "s",
        Command::ShowDiff => "Return",
        Command::ShowBreakdown => "b",
        Command::PreviewComment | Command::CloseComment => "c",
        Command::Decide(Disposition::Accepted) => "a",
        Command::Decide(Disposition::Rejected) => "r",
        Command::Decide(Disposition::NeedsInvestigation) => "i",
        Command::Decide(Disposition::Undecided) => "u",
        Command::ShowTab(ReviewTab::Summary) => "1",
        Command::ShowTab(ReviewTab::Findings) => "2",
        Command::ShowTab(ReviewTab::Panel) => "3",
        Command::ShowTab(ReviewTab::Activity) => "4",
        _ => return None,
    })
}

/// The application, ready to open its window or to run headless.
#[must_use]
pub fn spec(options: Options) -> App<HostState> {
    AppSpec {
        min_size: Some((960.0, 600.0)),
        // Long enough for the mock to finish.
        scenes: &[
            ("inbox", |state: &mut HostState| {
                state.analyze_demo(60_000);
                state.dispatch(Command::CloseReview);
                state.follow_model();
            }),
            ("breakdown", |state: &mut HostState| {
                state.analyze_demo(60_000);
            }),
            ("diff", |state: &mut HostState| {
                state.dispatch(Command::OpenDemo);
                state.dispatch(Command::ShowDiff);
                state.dispatch(Command::ShowTab(ReviewTab::Summary));
                state.follow_model();
            }),
            ("analyzing", |state: &mut HostState| {
                state.analyze_demo(1_500);
            }),
            ("finding", |state: &mut HostState| {
                state.analyze_demo(60_000);
                state.dispatch(Command::GoToFirstEvidence);
            }),
            ("panel", |state: &mut HostState| {
                state.analyze_demo(60_000);
                state.dispatch(Command::ShowTab(ReviewTab::Panel));
            }),
            ("comment", |state: &mut HostState| {
                state.analyze_demo(60_000);
                state.dispatch(Command::PreviewComment);
            }),
            ("palette", |state: &mut HostState| {
                state.analyze_demo(60_000);
                state.open_palette();
            }),
        ],
        poll: Some(HostState::poll),
        on_key: Some(HostState::key),
        ..AppSpec::without_init("Docket", SIZE, view::view)
    }
    .with_init(move || HostState::new(options))
    .on_key_capture(HostState::palette_shortcut)
}

#[cfg(test)]
mod tests {
    use docket_workspace::PaletteResults;

    use super::*;

    /// The palette teaches the shortcuts, so they have to be the real ones.
    #[test]
    fn the_shortcuts_the_palette_shows_do_what_it_says() {
        let folder = tempfile::tempdir().expect("temporary directory");
        let mut state = HostState::new(Options {
            data_folder: folder.path().to_owned(),
            first: None,
            dark: None,
            mock: docket_analysis::MockBehavior::Normal,
            orchestrator: None,
            diagnostics: false,
            headless: false,
        });
        let mut checked = 0;
        for place in [Place::Breakdown, Place::Diff, Place::Inbox] {
            match place {
                Place::Breakdown => state.analyze_demo(60_000),
                Place::Diff => state.dispatch(Command::ShowDiff),
                Place::Inbox => state.dispatch(Command::CloseReview),
            }
            let screen = state.screen().expect("opens");
            for item in PaletteResults::search(&screen, &Queue::default(), "").items {
                let (PaletteAction::Run(command), Some(shortcut)) =
                    (&item.action, shortcut_for(&item.action))
                else {
                    continue;
                };
                let key = match shortcut {
                    "Return" => Key::Enter,
                    letter => Key::Text(letter.to_owned()),
                };
                assert_eq!(command_for(&key, place, false).as_ref(), Some(command));
                checked += 1;
            }
        }
        assert_eq!(checked, 22);
    }
}
