//! The demo review in the real view tree, driven by clicks and keys through Rune's headless
//! runtime: layout, hit testing, focus and the view all run; only the pixels are missing.

use docket_analysis::MockBehavior;
use docket_desktop_host::app::{self, HostState};
use docket_desktop_host::options::Options;
use docket_domain::decision::Disposition;
use docket_workspace::{ReviewScreen, ReviewTab, Screen};
use rune::{Env, Key, KeyEvent, Mods, Runtime};

#[cfg(test)]
mod support {
    use std::path::Path;

    use super::*;

    pub(super) struct Window {
        runtime: Runtime<HostState>,
    }

    impl Window {
        pub(super) fn open(folder: &Path, mock: MockBehavior) -> Self {
            let options = Options {
                data_folder: folder.to_owned(),
                first: None,
                dark: Some(false),
                mock,
            };
            let runtime =
                app::spec(options).headless_runtime((1360.0, 860.0), Env::new(false, 1.0));
            let mut window = Self { runtime };
            window.settle(0.1);
            window
        }

        /// Lets this much of the window's time pass, a frame at a time.
        pub(super) fn settle(&mut self, seconds: f64) {
            let frame = 1.0 / 20.0;
            let mut passed = 0.0;
            while passed < seconds {
                self.runtime.frame(frame);
                passed += frame;
            }
        }

        pub(super) fn click(&mut self, key: &str) {
            assert!(self.runtime.find(key).is_some(), "{key} is on screen");
            self.runtime.click(key);
            self.settle(0.2);
        }

        pub(super) fn press(&mut self, key: Key) {
            self.runtime.key(KeyEvent {
                key,
                mods: Mods::default(),
            });
            self.settle(0.2);
        }

        pub(super) fn type_text(&mut self, text: &str) {
            self.press(Key::Text(text.to_owned()));
        }

        pub(super) fn has(&self, key: &str) -> bool {
            self.runtime.find(key).is_some()
        }

        pub(super) fn marked(&self) -> Option<(&str, u32, u32)> {
            self.runtime.state.marked_lines()
        }

        pub(super) fn review(&self) -> ReviewScreen {
            match self.runtime.state.screen() {
                Ok(Screen::Review(review)) => *review,
                other => panic!("no review is open: {other:?}"),
            }
        }

        /// The accessibility tree as text.
        pub(super) fn accessibility(&self) -> String {
            self.runtime.accessibility_json().to_string()
        }

        /// Opens the demo and waits for its analysis.
        pub(super) fn analyze_demo(&mut self) {
            self.click("open-demo");
            self.click("action/Analyze");
            self.settle(5.0);
        }
    }

    pub(super) fn finding_key(review: &ReviewScreen, position: usize) -> String {
        format!("finding/{}", review.findings[position].id)
    }
}

use support::{Window, finding_key};

#[test]
fn clicking_a_finding_marks_exactly_its_evidence_in_the_diff() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.analyze_demo();
    let review = window.review();
    window.click(&finding_key(&review, 0));
    assert_eq!(window.marked(), Some(("src/api/projects.ts", 28, 30)));
    window.click(&finding_key(&review, 1));
    assert_eq!(window.marked(), Some(("test/projects.test.ts", 12, 15)));
}

#[test]
fn a_whole_review_by_keyboard_survives_a_restart() {
    let folder = tempfile::tempdir().expect("temporary directory");
    {
        let mut window = Window::open(folder.path(), MockBehavior::Normal);
        window.type_text("d");
        window.type_text("s");
        window.settle(5.0);
        window.press(Key::Enter);
        assert_eq!(window.marked(), Some(("src/api/projects.ts", 28, 30)));
        window.type_text("n");
        // In the note field, letters are text and not shortcuts.
        window.type_text("rai");
        window.press(Key::Enter);
        let card = window.review().finding.expect("selected");
        assert_eq!(card.history, ["Note: rai"]);
        assert_eq!(card.row.disposition, Disposition::Undecided);
        window.click("judge/Accept");
        window.type_text("j");
        window.type_text("i");
    }
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.press(Key::Enter);
    let review = window.review();
    let dispositions: Vec<Disposition> =
        review.findings.iter().map(|row| row.disposition).collect();
    assert_eq!(
        dispositions,
        [
            Disposition::Accepted,
            Disposition::NeedsInvestigation,
            Disposition::Undecided,
            Disposition::Undecided
        ]
    );
    assert_eq!(review.finding.expect("selected").history.len(), 2);
}

#[test]
fn the_panel_leads_back_to_the_source() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.analyze_demo();
    window.type_text("3");
    assert_eq!(window.review().tab, ReviewTab::Panel);
    assert!(window.has("panel/accepted"));
    // The matrix cell of the removed test.
    window.click("panel/1/0-1/link");
    assert_eq!(window.marked(), Some(("test/projects.test.ts", 12, 15)));
}

#[test]
fn a_refused_panel_shows_why_and_the_diff_stays() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::BreaksItsPanel);
    window.analyze_demo();
    window.type_text("3");
    assert!(window.has("panel/rejected"));
    assert!(!window.has("panel/accepted"));
    assert!(window.has("diff"));
    assert!(!window.accessibility().contains("alert('hello')"));
}

#[test]
fn a_run_can_be_cancelled_while_it_streams() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::StallsAt(8));
    window.click("open-demo");
    window.click("action/Analyze");
    window.settle(1.0);
    assert!(window.has("review/progress"));
    window.click("action/Cancel analysis");
    assert!(!window.has("review/progress"));
    assert!(window.has("warning-0"));
    assert!(window.has("action/Analyze again"));
}

#[test]
fn screen_readers_get_names_roles_and_states() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.analyze_demo();
    let tree = window.accessibility();
    for expected in [
        "Any signed-in user can change any project, high, cites code, undecided",
        "Updates may deserve an audit log entry, info, unsupported suggestion, undecided",
        "src/api/projects.ts, modified +14 −3, 2 findings",
        "Changed code at src/api/projects.ts:28–30 (after). Matches the source",
        "Note on this finding",
    ] {
        assert!(tree.contains(expected), "{expected}");
    }
}

#[test]
fn a_second_docket_explains_why_it_has_nothing_to_show() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let _first = Window::open(folder.path(), MockBehavior::Normal);
    let second = Window::open(folder.path(), MockBehavior::Normal);
    assert!(
        second
            .accessibility()
            .contains("another Docket is using this data folder")
    );
}
