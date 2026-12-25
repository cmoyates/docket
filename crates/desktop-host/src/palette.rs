//! The open command palette: its search field, its selection and its keys.

use docket_workspace::{Command, PaletteAction, PaletteItem, PaletteResults, ReviewTab};
use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::app::{HostState, NOTE_FIELD};

/// The element that holds the search field.
pub(crate) const SEARCH_FIELD: &str = "palette/search";
/// The element that holds the results.
pub(crate) const RESULTS: &str = "palette/results";

#[derive(Default)]
pub(crate) struct Palette {
    pub(crate) search: TextEdit,
    /// What is selected, or `None` for the first result. It is not a position, because the results
    /// can change below it while an analysis runs.
    selected: Option<PaletteAction>,
}

impl Palette {
    pub(crate) fn selected_position(&self, items: &[PaletteItem]) -> usize {
        items
            .iter()
            .position(|item| Some(&item.action) == self.selected.as_ref())
            .unwrap_or_default()
    }
}

pub(crate) fn item_key(position: usize) -> String {
    format!("palette/item-{position}")
}

impl HostState {
    /// Hears every key before the focused field does. Only the palette's own shortcut is taken.
    pub(crate) fn palette_shortcut(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        // `cmd` is Command on a Mac and Control elsewhere.
        let pressed = event.mods.cmd
            && !event.mods.alt
            && !event.mods.shift
            && matches!(&event.key, Key::Text(text) if text.eq_ignore_ascii_case("k"));
        if pressed && !tx.key_repeat() {
            if self.palette.is_some() {
                self.close_palette();
            } else {
                self.open_palette();
                tx.focus_when_shown(SEARCH_FIELD, false);
            }
        }
        pressed
    }

    pub(crate) fn open_palette(&mut self) {
        if self.docket.is_ok() {
            self.palette = Some(Palette::default());
        }
    }

    pub(crate) fn close_palette(&mut self) {
        self.palette = None;
    }

    /// What the open palette lists.
    pub(crate) fn palette_results(&self) -> PaletteResults {
        match (&self.palette, &self.docket) {
            (Some(palette), Ok(model)) => {
                PaletteResults::search(&model.screen(), &model.queue(), &palette.search.text)
            }
            _ => PaletteResults::default(),
        }
    }

    /// The arrow keys, while the cursor stays in the search field.
    pub(crate) fn palette_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let composing = self
            .palette
            .as_ref()
            .is_some_and(|palette| palette.search.preedit().is_some());
        let forward = match event.key {
            Key::Down => true,
            Key::Up => false,
            _ => return false,
        };
        if composing {
            return false;
        }
        let items = self.palette_results().items;
        if let Some(palette) = &mut self.palette {
            let position = palette.selected_position(&items);
            let next = if forward {
                (position + 1).min(items.len().saturating_sub(1))
            } else {
                position.saturating_sub(1)
            };
            palette.selected = items.into_iter().nth(next).map(|item| item.action);
            tx.scroll_into_view_in(RESULTS, item_key(next));
        }
        true
    }

    /// The search changed: the best result is selected again.
    pub(crate) fn palette_searched(&mut self, tx: &mut Tx) {
        if let Some(palette) = &mut self.palette {
            palette.selected = None;
            tx.scroll_into_view_in(RESULTS, item_key(0));
        }
    }

    pub(crate) fn run_selected(&mut self, tx: &mut Tx) {
        let items = self.palette_results().items;
        let position = self
            .palette
            .as_ref()
            .map_or(0, |palette| palette.selected_position(&items));
        if let Some(item) = items.into_iter().nth(position) {
            self.run_from_palette(item.action, tx);
        }
    }

    pub(crate) fn run_from_palette(&mut self, action: PaletteAction, tx: &mut Tx) {
        self.close_palette();
        match action {
            PaletteAction::Run(command) => self.dispatch(command),
            PaletteAction::WriteNote => self.write_note(tx),
            PaletteAction::ToggleSplit => self.diff.toggle_split(),
            PaletteAction::ToggleQueue => self.toggle_queue(),
        }
    }

    pub(crate) fn write_note(&mut self, tx: &mut Tx) {
        self.dispatch(Command::ShowTab(ReviewTab::Findings));
        tx.focus_when_shown(NOTE_FIELD, true);
    }
}
