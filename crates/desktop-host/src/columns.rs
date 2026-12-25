//! Which columns fit beside the middle of the window.

use crate::app::Place;

/// The width of the decision queue.
pub(crate) const QUEUE: f32 = 272.0;
/// The width of the list of changed files, beside the diff.
pub(crate) const FILES: f32 = 280.0;
/// The width of the panel with the findings.
pub(crate) const PANEL: f32 = 470.0;
/// The least that the inbox or the breakdown needs, and a diff that shares its side.
const MIDDLE: f32 = 420.0;
/// The least that a diff needs before both lists are beside it.
const ROOMY_DIFF: f32 = 520.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Columns {
    pub(crate) queue: bool,
    pub(crate) files: bool,
}

impl Columns {
    /// `wish` is what the reviewer asked for, if anything. A window that is too narrow shows the
    /// file list beside the diff and not the queue, unless the reviewer asked for the queue.
    pub(crate) fn fit(width: f32, place: Place, wish: Option<bool>) -> Self {
        let wanted = wish.unwrap_or(true);
        let (queue, files) = match place {
            Place::Inbox => (width >= QUEUE + MIDDLE, false),
            Place::Breakdown => (width >= QUEUE + MIDDLE + PANEL, false),
            Place::Diff => {
                let both = width >= QUEUE + FILES + ROOMY_DIFF + PANEL;
                let instead = wish == Some(true) && width >= QUEUE + MIDDLE + PANEL;
                (both || instead, both || !instead)
            }
        };
        Self {
            queue: queue && wanted,
            files,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit(width: f32, place: Place, wish: Option<bool>) -> (bool, bool) {
        let columns = Columns::fit(width, place, wish);
        (columns.queue, columns.files)
    }

    #[test]
    fn the_queue_is_beside_every_screen_with_room_for_it() {
        for place in [Place::Inbox, Place::Breakdown] {
            assert_eq!(fit(1440.0, place, None), (true, false));
            assert_eq!(fit(1440.0, place, Some(false)), (false, false));
        }
        assert_eq!(fit(1600.0, Place::Diff, None), (true, true));
        assert_eq!(fit(1600.0, Place::Diff, Some(false)), (false, true));
    }

    #[test]
    fn a_narrower_diff_has_one_list_and_the_reviewer_can_choose_which() {
        assert_eq!(fit(1360.0, Place::Diff, None), (false, true));
        assert_eq!(fit(1360.0, Place::Diff, Some(true)), (true, false));
        assert_eq!(fit(1360.0, Place::Diff, Some(false)), (false, true));
    }

    #[test]
    fn the_smallest_window_keeps_the_review() {
        assert_eq!(fit(960.0, Place::Inbox, None), (true, false));
        for wish in [None, Some(true), Some(false)] {
            assert_eq!(fit(960.0, Place::Breakdown, wish), (false, false));
            assert_eq!(fit(960.0, Place::Diff, wish), (false, true));
        }
    }
}
