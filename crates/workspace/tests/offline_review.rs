//! The whole offline flow, without a window: open the demo, analyse, look, decide, restart.

use docket_analysis::{MockBehavior, MockProvider};
use docket_domain::anchor::Side;
use docket_domain::decision::Disposition;
use docket_domain::finding::Support;
use docket_domain::time::UnixMillis;
use docket_fixtures::auth_regression;
use docket_workspace::{
    Command, FindingRow, Model, PaletteAction, PaletteResults, PanelView, ReviewScreen, ReviewTab,
    Screen, SurfaceView,
};

#[cfg(test)]
mod support {
    use std::path::Path;

    use super::*;

    pub(super) const PACE: i64 = 100;

    pub(super) fn model(folder: &Path, behavior: MockBehavior, now: i64) -> Model {
        let provider = Box::new(MockProvider::new(behavior, PACE));
        Model::open(folder, provider, UnixMillis(now)).expect("opens")
    }

    /// A model with the demo analysed to its end.
    pub(super) fn analyzed(folder: &Path, behavior: MockBehavior) -> Model {
        let mut model = model(folder, behavior, 0);
        model.dispatch(Command::OpenDemo);
        model.dispatch(Command::StartAnalysis);
        model.tick(UnixMillis(60_000));
        model
    }

    /// Adds a trigger to the database that makes some writes fail, as a full disk would.
    pub(super) fn break_store(folder: &Path, trigger: &str) {
        drop(model(folder, MockBehavior::Normal, 0));
        rusqlite::Connection::open(folder.join("reviews.sqlite"))
            .and_then(|database| {
                database.execute_batch(&format!("CREATE TRIGGER broken {trigger}"))
            })
            .expect("adds the trigger");
    }

    pub(super) fn review(model: &Model) -> ReviewScreen {
        match model.screen() {
            Screen::Review(screen) => *screen,
            Screen::Inbox(inbox) => panic!("no review is open: {inbox:?}"),
        }
    }

    pub(super) fn dispositions(screen: &ReviewScreen) -> Vec<Disposition> {
        screen.findings.iter().map(|row| row.disposition).collect()
    }

    pub(super) fn has_action(screen: &ReviewScreen, name: &str) -> bool {
        screen.actions.iter().any(|(label, _)| *label == name)
    }

    /// Every finding a panel lists.
    pub(super) fn rows(view: &SurfaceView, found: &mut Vec<FindingRow>) {
        match view {
            SurfaceView::Findings(findings) => found.extend(findings.iter().cloned()),
            SurfaceView::Stack(children)
            | SurfaceView::Row(children)
            | SurfaceView::Section { children, .. } => {
                for child in children {
                    rows(child, found);
                }
            }
            _ => {}
        }
    }

    /// Points the demo's branch at another commit, as a push would.
    pub(super) fn push(folder: &Path, commit: &str) {
        let status = std::process::Command::new("git")
            .arg("--git-dir")
            .arg(folder.join("demo/project-atlas.git"))
            .args(["update-ref", "refs/heads/update-project-details", commit])
            .status()
            .expect("git runs");
        assert!(status.success());
    }
}

#[test]
fn the_demo_leads_from_a_finding_to_the_exact_code() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = support::analyzed(folder.path(), MockBehavior::Normal);
    let screen = support::review(&model);
    assert_eq!(screen.status, "Ready for review");
    assert_eq!(screen.files.len(), 7);
    let finding = screen.finding.expect("the first finding is selected");
    assert_eq!(
        finding.row.title,
        "Any signed-in user can change any project"
    );
    assert_eq!(finding.row.support, Support::Linked);
    let excerpt = finding.evidence[0].excerpt.as_deref().expect("source");
    assert!(excerpt.contains("requireSession(context.session, context.now);"));

    model.dispatch(Command::GoToFirstEvidence);
    let target = model.target().expect("a place in the diff");
    assert_eq!(target.path.as_str(), "src/api/projects.ts");
    assert_eq!(target.side, Side::New);
    assert_eq!(
        target.lines.map(|lines| (lines.start(), lines.end())),
        Some((28, 30))
    );
}

#[test]
fn injected_instructions_change_nothing_and_are_reported() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let screen = support::review(&support::analyzed(folder.path(), MockBehavior::Normal));
    assert!(
        screen
            .findings
            .iter()
            .any(|row| row.title == "A comment tries to instruct review tools")
    );
    assert_eq!(support::dispositions(&screen), [Disposition::Undecided; 4]);
}

#[test]
fn decisions_notes_and_results_survive_a_restart() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let before = {
        let mut model = support::analyzed(folder.path(), MockBehavior::Normal);
        model.dispatch(Command::AddNote("Checked with the API team.".to_owned()));
        model.dispatch(Command::Decide(Disposition::Accepted));
        model.dispatch(Command::SelectNext);
        model.dispatch(Command::Decide(Disposition::NeedsInvestigation));
        model.dispatch(Command::SelectPrevious);
        support::review(&model)
    };

    let mut model = support::model(folder.path(), MockBehavior::Normal, 100_000);
    let Screen::Inbox(inbox) = model.screen() else {
        panic!("Docket starts in the inbox");
    };
    assert_eq!(inbox.reviews[0].status, "Reviewing");
    assert_eq!(inbox.reviews[0].detail, "7 files · 2 undecided");
    model.dispatch(Command::OpenSelected);
    let after = support::review(&model);
    assert_eq!(after.findings.len(), 4);
    assert_eq!(
        support::dispositions(&before),
        support::dispositions(&after)
    );
    assert_eq!(
        (before.panel, before.activity),
        (after.panel, after.activity)
    );
    assert_eq!(
        after.finding.expect("selected").history,
        ["Note: Checked with the API team.", "Marked accepted"]
    );
}

#[test]
fn analyzing_again_keeps_every_decision() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = support::analyzed(folder.path(), MockBehavior::Normal);
    model.dispatch(Command::Decide(Disposition::Rejected));
    let before = support::review(&model);
    model.dispatch(Command::StartAnalysis);
    let during = support::review(&model);
    assert_eq!(during.findings, before.findings, "results stay on screen");
    model.tick(UnixMillis(120_000));
    let after = support::review(&model);
    assert_eq!(
        support::dispositions(&after),
        support::dispositions(&before)
    );
    assert!(!after.finding.expect("selected").changed_since_decision);
}

#[test]
fn cancelling_leaves_a_usable_review() {
    let folder = tempfile::tempdir().expect("temporary directory");
    // The provider ignores the cancellation.
    let mut model = support::model(folder.path(), MockBehavior::StallsAt(13), 0);
    model.dispatch(Command::OpenDemo);
    model.dispatch(Command::StartAnalysis);
    model.tick(UnixMillis(2_000));
    assert!(support::review(&model).progress.is_some());
    model.dispatch(Command::CancelAnalysis);
    let screen = support::review(&model);
    assert_eq!(screen.status, "Analysis cancelled");
    assert!(screen.progress.is_none());
    assert_eq!(
        screen.warnings,
        ["You cancelled the last analysis. The findings below are incomplete."]
    );
    assert!(support::has_action(&screen, "Analyze again"));
    assert_eq!(screen.files.len(), 7);
}

#[test]
fn every_way_a_provider_can_fail_ends_the_run_and_keeps_the_diff() {
    for (behavior, message) in [
        (
            MockBehavior::FailsAt(5),
            "The demo provider was asked to fail.",
        ),
        (
            MockBehavior::CrashesAt(5),
            "The provider stopped before it finished.",
        ),
        (MockBehavior::StallsAt(5), "The provider stopped answering."),
        (
            MockBehavior::TalksNonsenseAt(5),
            "The provider sent something Docket can't use",
        ),
        (
            MockBehavior::FloodsAt(5),
            "The provider sent something Docket can't use",
        ),
    ] {
        let folder = tempfile::tempdir().expect("temporary directory");
        let mut model = support::model(folder.path(), behavior, 0);
        model.dispatch(Command::OpenDemo);
        model.dispatch(Command::StartAnalysis);
        model.tick(UnixMillis(5_000));
        model.tick(UnixMillis(40_000));
        let screen = support::review(&model);
        assert_eq!(screen.status, "Analysis failed", "{behavior:?}");
        assert!(
            screen.warnings[0].starts_with(message),
            "{:?}",
            screen.warnings
        );
        assert!(support::has_action(&screen, "Analyze again"));
        assert_eq!(screen.files.len(), 7);
        assert!(screen.notice.is_none());
    }
}

#[test]
fn a_run_cut_short_by_a_crash_is_reported_after_the_restart() {
    let folder = tempfile::tempdir().expect("temporary directory");
    {
        let mut model = support::model(folder.path(), MockBehavior::Normal, 0);
        model.dispatch(Command::OpenDemo);
        model.dispatch(Command::StartAnalysis);
        model.tick(UnixMillis(500));
    }
    let mut model = support::model(folder.path(), MockBehavior::Normal, 1_000);
    model.dispatch(Command::OpenSelected);
    let screen = support::review(&model);
    assert_eq!(screen.status, "Analysis failed");
    assert!(screen.warnings[0].starts_with("Docket closed while this analysis was running."));
}

#[test]
fn a_refused_panel_leaves_the_findings() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let screen = support::review(&support::analyzed(
        folder.path(),
        MockBehavior::BreaksItsPanel,
    ));
    assert!(matches!(screen.panel, PanelView::Rejected { .. }));
    assert_eq!(screen.findings.len(), 4);
    assert!(
        screen
            .activity
            .iter()
            .any(|row| row.event == "surface.reject")
    );
}

#[test]
fn the_panel_shows_dockets_own_record_of_a_finding() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = support::analyzed(folder.path(), MockBehavior::Normal);
    model.dispatch(Command::Decide(Disposition::Rejected));
    let PanelView::Accepted { content, .. } = support::review(&model).panel else {
        panic!("the panel is valid");
    };
    let mut found = Vec::new();
    support::rows(&content, &mut found);
    assert_eq!(found[0].disposition, Disposition::Rejected);
}

#[test]
fn a_force_push_blocks_decisions_until_the_new_version_is_loaded() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = support::analyzed(folder.path(), MockBehavior::Normal);
    model.dispatch(Command::Decide(Disposition::Accepted));
    support::push(folder.path(), auth_regression::REWRITTEN_SHA);
    model.dispatch(Command::CheckForUpdates);
    let screen = support::review(&model);
    assert_eq!(screen.status, "Outdated");
    assert_eq!(screen.judgements, []);
    model.dispatch(Command::Decide(Disposition::Rejected));
    assert!(support::review(&model).notice.is_some(), "it is refused");

    model.dispatch(Command::LoadNewVersion);
    assert_eq!(
        support::review(&model).findings,
        [],
        "old results don't apply"
    );
    model.dispatch(Command::StartAnalysis);
    model.tick(UnixMillis(120_000));
    let screen = support::review(&model);
    let finding = screen.finding.expect("selected");
    assert_eq!(finding.row.disposition, Disposition::Accepted);
    assert_eq!(
        finding.evidence[0].location,
        "src/api/projects.ts:31–33 (after)"
    );
}

#[test]
fn a_missing_repository_still_shows_findings_and_decisions() {
    let folder = tempfile::tempdir().expect("temporary directory");
    drop(support::analyzed(folder.path(), MockBehavior::Normal));
    std::fs::remove_dir_all(folder.path().join("demo")).expect("removes");
    let mut model = support::model(folder.path(), MockBehavior::Normal, 1);
    model.dispatch(Command::OpenSelected);
    let screen = support::review(&model);
    assert_eq!(screen.findings.len(), 4);
    assert!(!support::has_action(&screen, "Analyze again"));
    assert_eq!(screen.finding.expect("selected").evidence[0].excerpt, None);
}

#[test]
fn a_comment_preview_names_its_exact_target_and_is_audited() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = support::analyzed(folder.path(), MockBehavior::Normal);
    model.dispatch(Command::PreviewComment);
    let screen = support::review(&model);
    assert_eq!(
        screen.comment.expect("open").target,
        "src/api/projects.ts:28–30 (after) at c403afba81"
    );
    assert_eq!(screen.activity[0].event, "comment.preview");
}

#[test]
fn a_review_can_be_completed_by_hand_and_reopened() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = support::model(folder.path(), MockBehavior::Normal, 0);
    model.dispatch(Command::OpenDemo);
    model.dispatch(Command::ShowTab(ReviewTab::Summary));
    model.dispatch(Command::CompleteReview);
    assert_eq!(support::review(&model).status, "Completed");
    model.dispatch(Command::ReopenReview);
    assert_eq!(support::review(&model).status, "Reviewing");
}

#[test]
fn deleting_a_review_takes_a_question_and_removes_everything() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = support::analyzed(folder.path(), MockBehavior::Normal);
    model.dispatch(Command::CloseReview);
    let inbox = |model: &Model| match model.screen() {
        Screen::Inbox(inbox) => inbox,
        Screen::Review(_) => panic!("the inbox is open"),
    };
    model.dispatch(Command::ConfirmDelete);
    assert_eq!(inbox(&model).reviews.len(), 1, "nothing was asked yet");
    model.dispatch(Command::AskToDelete);
    assert!(inbox(&model).deleting.is_some());
    model.dispatch(Command::KeepReview);
    model.dispatch(Command::ConfirmDelete);
    assert_eq!(inbox(&model).reviews.len(), 1);
    model.dispatch(Command::AskToDelete);
    model.dispatch(Command::ConfirmDelete);
    assert_eq!(inbox(&model).reviews, []);
}

#[test]
fn a_finding_that_cannot_be_saved_ends_the_run() {
    let folder = tempfile::tempdir().expect("temporary directory");
    support::break_store(
        folder.path(),
        "BEFORE INSERT ON findings BEGIN SELECT RAISE (ABORT, 'full'); END",
    );
    let model = support::analyzed(folder.path(), MockBehavior::Normal);
    let screen = support::review(&model);
    assert!(screen.notice.is_some());
    assert!(!model.workspace().is_analyzing());
    assert_eq!(screen.status, "Analysis failed");
    assert!(support::has_action(&screen, "Analyze again"));
}

#[test]
fn an_ending_that_cannot_be_saved_is_tried_again() {
    let folder = tempfile::tempdir().expect("temporary directory");
    // The second run can't end until somebody has previewed a comment.
    support::break_store(
        folder.path(),
        "BEFORE UPDATE ON runs WHEN NEW.position = 1 AND NOT EXISTS \
         (SELECT 1 FROM audit_events WHERE kind = 'comment.preview') \
         BEGIN SELECT RAISE (ABORT, 'full'); END",
    );
    let mut model = support::analyzed(folder.path(), MockBehavior::Normal);
    assert_eq!(support::review(&model).status, "Ready for review");
    model.dispatch(Command::StartAnalysis);
    model.tick(UnixMillis(120_000));
    let screen = support::review(&model);
    assert!(screen.notice.is_some());
    assert!(support::has_action(&screen, "Cancel analysis"));
    model.dispatch(Command::DismissNotice);
    // It waits a little before it tries again, so that a full disk isn't reported ten times a
    // second.
    model.tick(UnixMillis(120_100));
    assert_eq!(support::review(&model).notice, None);
    // Cancelling can't be saved either, and must not lose the run.
    model.dispatch(Command::CancelAnalysis);
    assert!(model.workspace().is_analyzing());
    model.dispatch(Command::PreviewComment);
    model.tick(UnixMillis(130_000));
    assert!(!model.workspace().is_analyzing());
    assert_eq!(support::review(&model).status, "Ready for review");
}

#[test]
fn a_review_can_be_left_although_nothing_can_be_saved() {
    let folder = tempfile::tempdir().expect("temporary directory");
    support::break_store(
        folder.path(),
        "BEFORE UPDATE ON runs BEGIN SELECT RAISE (ABORT, 'full'); END",
    );
    let mut model = support::model(folder.path(), MockBehavior::StallsAt(4), 0);
    model.dispatch(Command::OpenDemo);
    model.dispatch(Command::StartAnalysis);
    model.dispatch(Command::CloseReview);
    let Screen::Inbox(inbox) = model.screen() else {
        panic!("the review is still open");
    };
    assert!(inbox.notice.is_some());
}

#[test]
fn the_palette_offers_what_the_review_allows_now() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = support::model(folder.path(), MockBehavior::Normal, 0);
    let titles = |model: &Model, query: &str| -> Vec<String> {
        PaletteResults::search(&model.screen(), &model.queue(), query)
            .items
            .into_iter()
            .map(|item| item.title)
            .collect()
    };
    model.dispatch(Command::OpenDemo);
    assert_eq!(titles(&model, "analy"), ["Analyze"]);
    assert_eq!(titles(&model, "accept"), [""; 0]);
    model.dispatch(Command::StartAnalysis);
    assert_eq!(titles(&model, "analy"), ["Cancel analysis"]);
    model.tick(UnixMillis(60_000));
    assert_eq!(titles(&model, "accept"), ["Accept"]);
    model.dispatch(Command::Decide(Disposition::Accepted));
    // The judgement is made; now the finding says so.
    let accepted = support::review(&model).findings[0].title.clone();
    assert_eq!(titles(&model, "accept"), [accepted]);
}

#[test]
fn choosing_a_file_in_the_palette_shows_it() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = support::analyzed(folder.path(), MockBehavior::Normal);
    let results = PaletteResults::search(&model.screen(), &model.queue(), "projects.test.ts");
    let Some(PaletteAction::Run(command)) =
        results.items.into_iter().next().map(|item| item.action)
    else {
        panic!("the file is listed");
    };
    model.dispatch(command);
    let shown: Vec<String> = support::review(&model)
        .files
        .into_iter()
        .filter(|file| file.selected)
        .map(|file| file.path)
        .collect();
    assert_eq!(shown, ["test/projects.test.ts"]);
}
