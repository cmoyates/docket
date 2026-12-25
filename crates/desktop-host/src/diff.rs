//! The only module that knows Rune Kit's diff view. It takes Docket's snapshot and anchors, and
//! keeps `rune_kit_core::diff` types to itself.

use docket_domain::anchor::{LineRange, Side};
use docket_domain::snapshot::{ChangedFile, FileStatus, ReviewSnapshot};
use docket_domain::source::SourceText;
use docket_domain::text::reveal_hidden_characters;
use docket_workspace::{OpenReview, Sources, Target};
use rune::{El, KeyEvent, Tx};
use rune_kit_core::Kit;
use rune_kit_core::diff::{self, DiffMode, DiffState, DiffView, FileDiff, LineRef};

use crate::app::HostState;

/// The diff on screen, and which snapshot it shows.
#[derive(Default)]
pub(crate) struct ReviewDiff {
    state: DiffState,
    shows: Option<Shown>,
    marked: Option<Marked>,
}

/// The cited lines. Rune's own selection would also cover lines of the other side in between.
struct Marked {
    file: usize,
    side: Side,
    lines: LineRange,
}

#[derive(PartialEq, Eq)]
struct Shown {
    base: String,
    head: String,
    repository: String,
    readable: bool,
}

impl Shown {
    fn new(snapshot: &ReviewSnapshot, sources: &Sources) -> Self {
        Self {
            base: snapshot.base.to_string(),
            head: snapshot.head.to_string(),
            repository: snapshot.repository.identity.to_string(),
            readable: matches!(sources, Sources::Loaded(_)),
        }
    }
}

const fn kit_side(side: Side) -> diff::Side {
    match side {
        Side::Old => diff::Side::Old,
        Side::New => diff::Side::New,
    }
}

impl ReviewDiff {
    /// Shows the open review's snapshot. Returns whether that changed anything.
    pub(crate) fn follow(&mut self, open: Option<&OpenReview>) -> bool {
        let shows = open.map(|open| Shown::new(open.snapshot(), open.sources()));
        if shows == self.shows {
            return false;
        }
        let mode = self.state.mode();
        self.state = DiffState::new(open.map_or_else(Vec::new, files));
        self.state.set_mode(mode);
        self.shows = shows;
        self.marked = None;
        true
    }

    /// Scrolls to `target` and marks its lines.
    pub(crate) fn go_to(&mut self, target: &Target, snapshot: &ReviewSnapshot, tx: &mut Tx) {
        let Some(file) = snapshot
            .files
            .iter()
            .position(|file| file.path(target.side) == Some(&target.path))
        else {
            return;
        };
        let Some(lines) = target.lines else {
            self.state.scroll_to_file(file, tx);
            self.marked = None;
            return;
        };
        let first = LineRef::new(kit_side(target.side), lines.start());
        self.state.scroll_to_line(file, first, tx);
        self.marked = Some(Marked {
            file,
            side: target.side,
            lines,
        });
    }

    fn marks(&self, file: usize, side: diff::Side, line: u32) -> bool {
        self.marked.as_ref().is_some_and(|marked| {
            marked.file == file && kit_side(marked.side) == side && marked.lines.contains(line)
        })
    }

    /// The marked lines as Docket counts them, for tests of what a jump did.
    pub(crate) fn marked(&self) -> Option<(&str, u32, u32)> {
        let marked = self.marked.as_ref()?;
        let path = self.state.files().get(marked.file)?.path();
        Some((path, marked.lines.start(), marked.lines.end()))
    }

    pub(crate) fn is_split(&self) -> bool {
        self.state.mode() == DiffMode::Split
    }

    pub(crate) fn toggle_split(&mut self) {
        self.state.set_mode(if self.is_split() {
            DiffMode::Unified
        } else {
            DiffMode::Split
        });
    }

    /// `[` and `]` move between files; the arrows and Page keys move the line cursor.
    pub(crate) fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        self.state.key(event, tx)
    }
}

/// Draws the diff.
pub(crate) fn view(state: &HostState, kit: &Kit) -> El {
    DiffView::new(
        |state: &HostState| &state.diff.state,
        |state: &mut HostState| &mut state.diff.state,
    )
    .key("diff")
    .scroll_bar(true)
    .marked_line(|state: &HostState, file, side, line| state.diff.marks(file, side, line))
    .build(state, kit)
}

fn files(open: &OpenReview) -> Vec<FileDiff> {
    let text = |file: &ChangedFile, side| {
        let Sources::Loaded(sources) = open.sources() else {
            return None;
        };
        sources.get(file.blob(side)?).map(SourceText::to_text)
    };
    let path = |file: &ChangedFile, side| {
        file.path(side)
            .map(|path| reveal_hidden_characters(path.as_str()).into_owned())
    };
    open.snapshot()
        .files
        .iter()
        .map(|file| {
            let old = text(file, Side::Old).unwrap_or_default();
            let new = text(file, Side::New).unwrap_or_default();
            let mut shown = FileDiff::between(
                path(file, Side::Old),
                path(file, Side::New),
                &reveal_hidden_characters(&old),
                &reveal_hidden_characters(&new),
            );
            shown.binary = file.binary;
            shown.status = match file.status {
                FileStatus::Added => diff::FileStatus::Added,
                FileStatus::Deleted => diff::FileStatus::Deleted,
                FileStatus::Renamed => diff::FileStatus::Renamed,
                FileStatus::Copied => diff::FileStatus::Copied,
                FileStatus::Modified | FileStatus::TypeChanged => diff::FileStatus::Modified,
            };
            shown
        })
        .collect()
}
