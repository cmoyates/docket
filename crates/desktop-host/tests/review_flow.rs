//! The demo review in the real view tree, driven by clicks and keys through Rune's headless
//! runtime: layout, hit testing, focus and the view all run; only the pixels are missing.

use std::time::{Duration, Instant};

use docket_analysis::MockBehavior;
use docket_desktop_host::app::{self, HostState};
use docket_desktop_host::options::{First, Options};
use docket_domain::decision::Disposition;
use docket_domain::text::Title;
use docket_fixtures::{RepositoryBuilder, TreeFile};
use docket_workspace::{BreakdownView, NewReview, ReviewScreen, ReviewTab, ReviewView, Screen};
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

#[cfg(test)]
mod support {
    use std::path::Path;

    use super::*;

    pub(super) struct Window {
        runtime: Runtime<HostState>,
    }

    impl Window {
        pub(super) fn open(folder: &Path, mock: MockBehavior) -> Self {
            Self::open_on(folder, mock, None)
        }

        fn open_on(folder: &Path, mock: MockBehavior, first: Option<First>) -> Self {
            let options = Options {
                data_folder: folder.to_owned(),
                first,
                dark: Some(false),
                mock,
                orchestrator: None,
                diagnostics: false,
                headless: false,
            };
            let runtime =
                app::spec(options).headless_runtime((1360.0, 860.0), Env::new(false, 1.0));
            let mut window = Self { runtime };
            window.settle(0.1);
            window
        }

        /// Lets this much of the window's time pass, a frame at a time.
        pub(super) fn settle(&mut self, seconds: f64) {
            self.runtime.state.finish_reading();
            let frame = 1.0 / 20.0;
            let mut passed = 0.0;
            while passed < seconds {
                self.runtime.frame(frame);
                passed += frame;
            }
        }

        pub(super) fn resize(&mut self, width: f32) {
            self.runtime.set_viewport((width, 860.0), 1.0);
            self.settle(0.2);
        }

        /// The elements of the decision queue that open a review, in order.
        pub(super) fn queued(&self) -> Vec<String> {
            let model = self.runtime.state.queue();
            model
                .rows()
                .map(|review| format!("queue/{}", review.id))
                .collect()
        }

        /// Reviews a small change in a repository of its own, then closes it.
        pub(super) fn with_small_change(folder: &Path) -> Self {
            let repository = folder.join("small.git");
            let mut builder = RepositoryBuilder::create(&repository).expect("creates");
            let mut commit = |content: &str, parent: Option<&str>| {
                let file = TreeFile {
                    path: "a.ts",
                    content: content.as_bytes(),
                };
                builder.commit("change", parent, &[file]).expect("commits")
            };
            let target = commit("let a = 1;\n", None);
            let head = commit("let a = 2;\n", Some(&target));
            let change = NewReview {
                title: Title::new("Small change").expect("valid"),
                repository,
                target,
                head,
            };
            let mut window =
                Self::open_on(folder, MockBehavior::Normal, Some(First::Change(change)));
            window.press(Key::Escape);
            window
        }

        pub(super) fn click(&mut self, key: &str) {
            assert!(self.runtime.find(key).is_some(), "{key} is on screen");
            self.runtime.click(key);
            self.settle(0.2);
        }

        pub(super) fn press(&mut self, key: Key) {
            self.press_with(key, Mods::NONE);
        }

        fn press_with(&mut self, key: Key, mods: Mods) {
            self.runtime.key(KeyEvent { key, mods });
            self.settle(0.2);
        }

        pub(super) fn toggle_palette(&mut self) {
            self.press_with(Key::Text("k".to_owned()), Mods::CMD);
        }

        /// The accessible names of the palette's results, the selected one marked.
        pub(super) fn palette(&self) -> Vec<String> {
            self.outline()
                .lines()
                .skip_while(|line| !line.contains("\"Results\""))
                .filter_map(|line| line.trim().strip_prefix("list-box-option "))
                .map(ToOwned::to_owned)
                .collect()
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

        /// The name of the selected item of the breakdown.
        pub(super) fn selected_change(&self) -> Option<String> {
            let BreakdownView::Ready { sections, .. } = self.review().breakdown else {
                panic!("the change was read");
            };
            let mut items = sections.into_iter().flat_map(|(_, items)| items);
            items.find(|item| item.selected).map(|item| item.name)
        }

        /// The accessibility tree as text.
        pub(super) fn accessibility(&self) -> String {
            self.runtime.accessibility_json().to_string()
        }

        /// Roles, names and states, indented as they nest. The inside of the diff is Rune Kit's.
        pub(super) fn outline(&self) -> String {
            let tree = serde_json::from_str(&self.accessibility()).expect("JSON");
            let mut lines = Vec::new();
            describe(&tree, 0, &mut lines);
            lines.join("\n")
        }

        /// What Rune's own accessibility audit objects to, except that the text inside Rune
        /// Kit's field is a small target. The whole field around it takes clicks.
        pub(super) fn audit(&self) -> Vec<String> {
            self.runtime
                .a11y_audit()
                .iter()
                .filter(|issue| issue.key.as_deref() != Some("input"))
                .map(|issue| format!("{issue:?}"))
                .collect()
        }

        /// Opens the demo and waits for its analysis.
        pub(super) fn analyze_demo(&mut self) {
            self.click("open-demo");
            self.click("action/Analyze");
            self.settle(5.0);
        }
    }

    fn describe(node: &Value, depth: usize, lines: &mut Vec<String>) {
        let text = |field: &str| node[field].as_str().unwrap_or_default();
        let named = !text("name").is_empty();
        if named {
            let states = match &node["states"] {
                Value::Array(states) if !states.is_empty() => format!(" {states:?}"),
                _ => String::new(),
            };
            let states = states.replace("String(", "").replace(')', "");
            lines.push(format!(
                "{}{} {:?}{states}",
                "  ".repeat(depth),
                text("role"),
                text("name")
            ));
        }
        if text("key") != "diff" {
            for child in node["children"].as_array().into_iter().flatten() {
                describe(child, depth + usize::from(named), lines);
            }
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
    // Selecting a finding leaves the breakdown in place, and shows which change it is about.
    window.click(&finding_key(&review, 0));
    assert_eq!(window.review().view, ReviewView::Breakdown);
    assert_eq!(window.selected_change().as_deref(), Some("updateProject"));
    window.press(Key::Enter);
    assert_eq!(window.marked(), Some(("src/api/projects.ts", 28, 30)));
    // In the diff, selecting another goes there.
    window.click(&finding_key(&review, 1));
    assert_eq!(window.marked(), Some(("test/projects.test.ts", 12, 15)));
}

#[test]
fn a_review_opens_on_what_changed_and_the_diff_is_one_step_behind() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    // Nothing has been analyzed.
    window.click("open-demo");
    assert!(window.has("breakdown"));
    assert!(!window.has("diff") && !window.has("files"));
    window.press(Key::Down);
    assert_eq!(window.selected_change().as_deref(), Some("updateProject"));
    window.press(Key::Down);
    assert_eq!(window.selected_change().as_deref(), Some("formatOwner"));
    window.press(Key::Enter);
    assert!(window.has("diff") && window.has("files"));
    assert!(!window.has("breakdown"));
    assert_eq!(window.marked(), Some(("src/util/format.ts", 1, 3)));
    // Back to the same place, then to the inbox.
    window.press(Key::Escape);
    assert_eq!(window.selected_change().as_deref(), Some("formatOwner"));
    window.click("breakdown/item-2");
    assert_eq!(window.marked(), Some(("src/api/legacy.ts", 1, 4)));
    window.type_text("b");
    window.press(Key::Escape);
    assert!(window.has("inbox/list"));
}

#[test]
fn the_decision_queue_is_beside_every_screen_and_leads_from_review_to_review() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::with_small_change(folder.path());
    assert!(window.has("queue/sidebar") && window.has("inbox/list"));
    window.analyze_demo();
    let [demo, small] = &window.queued()[..] else {
        panic!("two reviews are listed");
    };
    let (demo, small) = (demo.clone(), small.clone());
    assert!(window.outline().contains("4 to decide"));
    window.type_text("a");
    assert!(window.outline().contains("3 to decide"));
    // What was begun in one review doesn't end up in another.
    window.type_text("n");
    window.type_text("unfinished");
    window.click(&small);
    assert_eq!(window.review().title, "Small change");
    window.click(&demo);
    window.type_text("n");
    window.type_text("!");
    window.press(Key::Enter);
    let history = window.review().finding.expect("selected").history;
    assert_eq!(history.last().map(String::as_str), Some("Note: !"));
    window.press(Key::Escape);
}

#[test]
fn the_keys_move_through_the_queue_and_hide_it() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::with_small_change(folder.path());
    window.analyze_demo();
    window.type_text("J");
    assert_eq!(window.review().title, "Small change");
    window.type_text("K");
    assert_ne!(window.review().title, "Small change");
    window.type_text("q");
    assert!(!window.has("queue/sidebar"));
    window.press(Key::Escape);
    assert!(!window.has("queue/sidebar"), "it stays hidden");
    window.type_text("q");
    assert!(window.has("queue/sidebar"));
}

#[test]
fn a_narrow_diff_keeps_its_files_until_the_queue_is_asked_for() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.analyze_demo();
    window.press(Key::Enter);
    assert!(window.has("files") && !window.has("queue/sidebar"));
    window.type_text("q");
    assert!(!window.has("files") && window.has("queue/sidebar"));
    window.resize(1600.0);
    assert!(window.has("files") && window.has("queue/sidebar"));
    window.resize(960.0);
    assert!(window.has("files") && !window.has("queue/sidebar"));
    assert!(window.has("diff"));
}

/// The other tests wait for the breakdown. A window doesn't: it draws, and time passes.
#[test]
fn a_large_change_appears_when_it_has_been_read() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let repository = folder.path().join("large.git");
    let mut builder = RepositoryBuilder::create(&repository).expect("creates");
    let mut commit = |value: u32, parent: Option<&str>| {
        let functions: Vec<String> = (0..5_000)
            .map(|number| format!("function f{number}() {{ return {value}; }}\n"))
            .collect();
        let text = functions.concat();
        let file = TreeFile {
            path: "a.ts",
            content: text.as_bytes(),
        };
        builder.commit("change", parent, &[file]).expect("commits")
    };
    let base = commit(1, None);
    let head = commit(2, Some(&base));
    let options = Options {
        data_folder: folder.path().join("data"),
        first: Some(First::Change(NewReview {
            title: Title::new("Large").expect("valid"),
            repository,
            target: base,
            head,
        })),
        dark: Some(false),
        mock: MockBehavior::Normal,
        orchestrator: None,
        diagnostics: false,
        headless: false,
    };
    let mut runtime = app::spec(options).headless_runtime((1360.0, 860.0), Env::new(false, 1.0));
    runtime.frame(0.05);
    assert!(runtime.find("breakdown/reading").is_some());
    let start = Instant::now();
    while runtime.find("breakdown/item-0").is_none() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "it never appears"
        );
        std::thread::sleep(Duration::from_millis(5));
        runtime.frame(0.05);
    }
    assert!(runtime.find("breakdown/hidden").is_some());
}

#[test]
fn a_change_shows_what_was_found_there() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.analyze_demo();
    let review = window.review();
    let id = review.findings[1].id.clone();
    // Its change is below the fold. Selecting it beside the breakdown brings it into view, and
    // only what is in view can be clicked.
    window.click(&finding_key(&review, 1));
    window.click(&format!("breakdown/finding/{id}"));
    let review = window.review();
    assert_eq!(review.finding.expect("selected").row.id, id);
    assert_eq!(review.view, ReviewView::Breakdown);
    // Moving to a change selects its first finding, so a judgement is about what is on screen.
    window.press(Key::Up);
    while window.selected_change().as_deref() != Some("updateProject") {
        window.press(Key::Up);
    }
    let review = window.review();
    assert_eq!(
        review.finding.expect("selected").row.id,
        review.findings[0].id
    );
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
    assert!(window.has("breakdown"));
    window.press(Key::Enter);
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
fn the_palette_finds_and_runs_a_command_by_keyboard() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.analyze_demo();
    window.toggle_palette();
    // Letters go to the search, not to the shortcuts behind it.
    window.type_text("rej");
    assert_eq!(
        window.palette(),
        [r#""Reject · Selected finding" ["selected"]"#]
    );
    window.press(Key::Enter);
    assert!(!window.has("palette/search"));
    assert_eq!(
        window.review().findings[0].disposition,
        Disposition::Rejected
    );
    // The shortcuts work again.
    window.type_text("a");
    assert_eq!(
        window.review().findings[0].disposition,
        Disposition::Accepted
    );
}

#[test]
fn the_palette_goes_to_a_file_with_the_arrow_keys_or_a_click() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.analyze_demo();
    let shown_files = |window: &Window| -> Vec<String> {
        let files = window.review().files.into_iter();
        files
            .filter(|file| file.selected)
            .map(|file| file.path)
            .collect()
    };
    window.toggle_palette();
    window.type_text("projects");
    let position = window
        .palette()
        .iter()
        .position(|name| name.contains("test/projects.test.ts "))
        .expect("listed");
    assert!(position > 0);
    for _ in 0..position {
        window.press(Key::Down);
    }
    window.press(Key::Enter);
    assert_eq!(shown_files(&window), ["test/projects.test.ts"]);
    window.toggle_palette();
    window.type_text("src/api/projects");
    window.click("palette/item-0");
    assert_eq!(shown_files(&window), ["src/api/projects.ts"]);
}

#[test]
fn the_palette_opens_from_the_note_and_gives_the_cursor_back() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.analyze_demo();
    window.type_text("n");
    window.type_text("so");
    window.toggle_palette();
    window.type_text("zzz");
    assert!(window.has("palette/empty"));
    // There is nothing to run.
    window.press(Key::Enter);
    assert!(window.has("palette/empty"));
    window.press(Key::Escape);
    assert!(!window.has("palette/empty"));
    window.type_text("lid");
    window.toggle_palette();
    window.toggle_palette();
    window.type_text("!");
    window.press(Key::Enter);
    let history = window.review().finding.expect("selected").history;
    assert_eq!(history, ["Note: solid!"]);
}

#[test]
fn the_palette_can_start_a_note() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.analyze_demo();
    window.type_text("1");
    window.toggle_palette();
    window.type_text("write");
    window.press(Key::Enter);
    window.type_text("check");
    window.press(Key::Enter);
    let history = window.review().finding.expect("selected").history;
    assert_eq!(history, ["Note: check"]);
}

#[test]
fn the_palette_keeps_its_selection_while_findings_arrive() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.click("open-demo");
    window.click("action/Analyze");
    window.toggle_palette();
    let selected = |window: &Window| -> (usize, String) {
        let names = window.palette().into_iter().enumerate();
        let mut selected = names.filter(|(_, name)| name.ends_with(r#" ["selected"]"#));
        selected.next().expect("one is selected")
    };
    while !selected(&window).1.contains("Show panel ") {
        window.press(Key::Down);
    }
    let before = selected(&window);
    window.settle(5.0);
    let after = selected(&window);
    assert_eq!(before.1, after.1);
    assert_ne!(before.0, after.0, "the results above it changed");
}

/// The semantic tree of every screen. Review a change here as you would a change to the design.
#[test]
fn screen_readers_get_names_roles_and_states() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    window.analyze_demo();
    window.type_text("c");
    insta::assert_snapshot!("findings", window.outline());
    window.type_text("3");
    window.press(Key::Enter);
    insta::assert_snapshot!("panel", window.outline());
    window.press(Key::Escape);
    window.press(Key::Escape);
    window.press(Key::Escape);
    insta::assert_snapshot!("inbox", window.outline());
    window.toggle_palette();
    insta::assert_snapshot!("palette", window.outline());
}

#[test]
fn every_screen_passes_runes_accessibility_audit() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut window = Window::open(folder.path(), MockBehavior::Normal);
    assert_eq!(window.audit(), [""; 0]);
    window.analyze_demo();
    for tab in ["1", "2", "3", "4"] {
        window.type_text(tab);
        assert_eq!(window.audit(), [""; 0], "tab {tab}");
    }
    window.press(Key::Enter);
    assert!(window.has("diff"));
    assert_eq!(window.audit(), [""; 0], "diff");
    window.toggle_palette();
    assert!(window.has("palette/results"));
    assert_eq!(window.audit(), [""; 0], "palette");
    window.press(Key::Escape);
    window.press(Key::Escape);
    window.press(Key::Escape);
    assert!(window.has("inbox/list"));
    assert_eq!(window.audit(), [""; 0]);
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
