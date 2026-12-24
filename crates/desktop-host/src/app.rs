//! The host's state, its clock and its keys.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use docket_analysis::{
    AnalysisProvider, LocalProvider, MockProvider, SidecarLimits, SidecarProvider,
};
use docket_domain::decision::Disposition;
use docket_domain::time::UnixMillis;
use docket_workspace::{Command, Model, ReviewTab, Screen};
use rune::{App, AppSpec, Key, KeyEvent, TextEdit, Tx};

use crate::diff::ReviewDiff;
use crate::options::{First, Options, orchestrator_command};
use crate::view;

/// The pause between the mock provider's events, in milliseconds.
const MOCK_PACE: i64 = 120;
/// How often a run in progress is polled.
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// The element that holds the note field.
pub(crate) const NOTE_FIELD: &str = "note-field";

/// Everything the window owns.
pub struct HostState {
    /// The application, or why it can't start.
    pub(crate) docket: Result<Model, String>,
    pub(crate) diff: ReviewDiff,
    pub(crate) note: TextEdit,
    /// `None` follows the system.
    pub(crate) dark: Option<bool>,
    /// The wall clock when the window's own clock read zero.
    started_at: UnixMillis,
    /// The last jump the diff has made.
    followed: u64,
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
            dark: options.dark,
            started_at,
            followed: 0,
        };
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

    fn follow_model(&mut self) -> bool {
        self.docket
            .as_ref()
            .is_ok_and(|model| self.diff.follow(model.workspace().current()))
    }

    /// Lets the application catch up with the clock, and the diff with the application.
    fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let Ok(model) = &mut self.docket else {
            return false;
        };
        let elapsed = Duration::try_from_secs_f64(clock).unwrap_or_default();
        let elapsed = i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX);
        let mut changed = model.tick(UnixMillis(self.started_at.0.saturating_add(elapsed)));
        if model.workspace().is_analyzing() {
            tx.wake_after(POLL_INTERVAL);
        }
        changed |= self.follow_model();
        if let Ok(model) = &self.docket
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
        }
        self.follow_model();
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if tx.text_focused() || event.mods.alt || event.mods.cmd || event.mods.ctrl {
            return false;
        }
        let in_review = matches!(self.screen(), Ok(Screen::Review(_)));
        let comment_open =
            matches!(self.screen(), Ok(Screen::Review(review)) if review.comment.is_some());
        let Some(command) = command_for(&event.key, in_review, comment_open) else {
            return match &event.key {
                Key::Text(text) if in_review && text == "n" => {
                    self.dispatch(Command::ShowTab(ReviewTab::Findings));
                    tx.focus_when_shown(NOTE_FIELD, true);
                    true
                }
                Key::Text(text) if in_review && text == "v" => {
                    self.diff.toggle_split();
                    true
                }
                _ => in_review && self.diff.key(event, tx),
            };
        };
        self.dispatch(command);
        true
    }
}

/// The keyboard shortcuts, as `docs/docket/keyboard.md` lists them.
fn command_for(key: &Key, in_review: bool, comment_open: bool) -> Option<Command> {
    let command = match key {
        Key::Text(text) => match (text.as_str(), in_review) {
            ("j", _) => Command::SelectNext,
            ("k", _) => Command::SelectPrevious,
            ("d", false) => Command::OpenDemo,
            ("x", false) => Command::AskToDelete,
            ("a", true) => Command::Decide(Disposition::Accepted),
            ("r", true) => Command::Decide(Disposition::Rejected),
            ("i", true) => Command::Decide(Disposition::NeedsInvestigation),
            ("u", true) => Command::Decide(Disposition::Undecided),
            ("c", true) if comment_open => Command::CloseComment,
            ("c", true) => Command::PreviewComment,
            ("s", true) => Command::StartAnalysis,
            ("1", true) => Command::ShowTab(ReviewTab::Summary),
            ("2", true) => Command::ShowTab(ReviewTab::Findings),
            ("3", true) => Command::ShowTab(ReviewTab::Panel),
            ("4", true) => Command::ShowTab(ReviewTab::Activity),
            _ => return None,
        },
        Key::Down if !in_review => Command::SelectNext,
        Key::Up if !in_review => Command::SelectPrevious,
        Key::Enter if in_review => Command::GoToFirstEvidence,
        Key::Enter => Command::OpenSelected,
        Key::Escape if !in_review => Command::KeepReview,
        Key::Escape if comment_open => Command::CloseComment,
        Key::Escape => Command::CloseReview,
        _ => return None,
    };
    Some(command)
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
            ("diff", |state: &mut HostState| {
                state.dispatch(Command::OpenDemo);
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
        ],
        poll: Some(HostState::poll),
        on_key: Some(HostState::key),
        ..AppSpec::without_init("Docket", (1360.0, 860.0), view::view)
    }
    .with_init(move || HostState::new(options))
}
