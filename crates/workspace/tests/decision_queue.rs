//! The decision queue beside every screen: what waits for the reviewer, over all reviews.

use std::path::Path;

use docket_analysis::{MockBehavior, MockProvider};
use docket_domain::decision::Disposition;
use docket_domain::finding::Severity;
use docket_domain::text::Title;
use docket_domain::time::UnixMillis;
use docket_fixtures::{RepositoryBuilder, TreeFile};
use docket_workspace::{
    Command, Model, NewReview, PaletteAction, PaletteResults, QueueRow, QueueSection, Screen,
};

#[cfg(test)]
mod support {
    use super::*;

    pub(super) fn model(folder: &Path, now: i64) -> Model {
        let provider = Box::new(MockProvider::new(MockBehavior::Normal, 100));
        Model::open(folder, provider, UnixMillis(now)).expect("opens")
    }

    /// Opens the review of a small change in a repository of its own.
    pub(super) fn open_small_change(model: &mut Model, folder: &Path) {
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
        model.dispatch(Command::ReviewChange(NewReview {
            title: Title::new("Small change").expect("valid"),
            repository,
            target,
            head,
        }));
    }

    /// Every section with the titles in it; the open review is marked.
    pub(super) fn outline(model: &Model) -> Vec<(QueueSection, Vec<String>)> {
        let title = |row: &QueueRow| {
            let mark = if row.current { "> " } else { "" };
            format!("{mark}{}", row.title)
        };
        let sections = model.queue().sections.into_iter();
        sections
            .map(|(section, rows)| (section, rows.iter().map(title).collect()))
            .collect()
    }

    pub(super) fn row(model: &Model, title: &str) -> QueueRow {
        let sections = model.queue().sections.into_iter();
        sections
            .flat_map(|(_, rows)| rows)
            .find(|row| row.title == title)
            .expect("listed")
    }
}

use support::{model, open_small_change, outline, row};

const DEMO: &str = "Let updateProject change the description";

#[test]
fn the_queue_follows_the_open_review_from_new_to_completed() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = model(folder.path(), 0);
    assert_eq!(model.queue().sections, []);
    model.dispatch(Command::OpenDemo);
    let marked = vec![format!("> {DEMO}")];
    assert_eq!(
        outline(&model),
        [(QueueSection::InProgress, marked.clone())]
    );
    assert_eq!(row(&model, DEMO).note, Some("New"));
    model.dispatch(Command::StartAnalysis);
    assert_eq!(row(&model, DEMO).note, Some("Analyzing"));
    model.tick(UnixMillis(60_000));
    assert_eq!(outline(&model), [(QueueSection::ToDecide, marked.clone())]);
    let before = model.queue().undecided;
    let severities = row(&model, DEMO).undecided;
    assert_eq!(
        severities.iter().map(|(_, count)| count).sum::<usize>(),
        before
    );
    assert!(severities.is_sorted_by(|left, right| left.0 > right.0));
    assert_eq!(
        severities.first().map(|(level, _)| *level),
        Some(Severity::High)
    );
    // Every decision counts at once, without leaving the review.
    model.dispatch(Command::Decide(Disposition::Rejected));
    assert_eq!(model.queue().undecided, before - 1);
    for _ in 1..before {
        model.dispatch(Command::SelectNext);
        model.dispatch(Command::Decide(Disposition::Accepted));
    }
    assert_eq!(model.queue().undecided, 0);
    assert_eq!(
        outline(&model),
        [(QueueSection::InProgress, marked.clone())]
    );
    assert_eq!(row(&model, DEMO).note, Some("Nothing left to decide"));
    model.dispatch(Command::CompleteReview);
    assert_eq!(outline(&model), [(QueueSection::Completed, marked)]);
}

#[test]
fn a_restart_and_the_inbox_show_the_same_queue() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut first = model(folder.path(), 0);
    first.dispatch(Command::OpenDemo);
    first.dispatch(Command::StartAnalysis);
    first.tick(UnixMillis(60_000));
    first.dispatch(Command::Decide(Disposition::Accepted));
    let open = row(&first, DEMO);
    first.dispatch(Command::CloseReview);
    let closed = row(&first, DEMO);
    assert!(open.current && !closed.current);
    assert_eq!(
        QueueRow {
            current: true,
            ..closed.clone()
        },
        open
    );
    drop(first);
    assert_eq!(row(&model(folder.path(), 60_000), DEMO), closed);
}

#[test]
fn another_review_opens_from_the_queue_and_the_first_keeps_its_place() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = model(folder.path(), 0);
    model.dispatch(Command::OpenDemo);
    model.dispatch(Command::StartAnalysis);
    model.tick(UnixMillis(60_000));
    model.dispatch(Command::CloseReview);
    open_small_change(&mut model, folder.path());
    let demo = row(&model, DEMO).id;
    assert_eq!(
        outline(&model),
        [
            (QueueSection::ToDecide, vec![DEMO.to_owned()]),
            (QueueSection::InProgress, vec!["> Small change".to_owned()]),
        ]
    );
    model.dispatch(Command::OpenReview(demo));
    assert!(row(&model, DEMO).current);
    let undecided = model.queue().undecided;
    model.dispatch(Command::Decide(Disposition::Accepted));
    // Moving goes in the order of the queue, and stops at its ends.
    model.dispatch(Command::OpenNextReview);
    assert!(row(&model, "Small change").current);
    model.dispatch(Command::OpenNextReview);
    assert!(row(&model, "Small change").current);
    assert_eq!(model.queue().undecided, undecided - 1);
    model.dispatch(Command::OpenPreviousReview);
    assert!(row(&model, DEMO).current);
}

#[test]
fn choosing_the_open_review_again_disturbs_nothing() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = model(folder.path(), 0);
    model.dispatch(Command::OpenDemo);
    model.dispatch(Command::StartAnalysis);
    model.dispatch(Command::ShowDiff);
    let before = model.screen();
    let id = row(&model, DEMO).id;
    model.dispatch(Command::OpenReview(id));
    assert_eq!(model.screen(), before);
    assert!(model.workspace().is_analyzing());
}

#[test]
fn switching_during_an_analysis_cancels_it_and_says_so() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = model(folder.path(), 0);
    open_small_change(&mut model, folder.path());
    let small = row(&model, "Small change").id;
    model.dispatch(Command::CloseReview);
    model.dispatch(Command::OpenDemo);
    model.dispatch(Command::StartAnalysis);
    model.dispatch(Command::OpenReview(small));
    assert!(row(&model, "Small change").current);
    assert_eq!(row(&model, DEMO).note, Some("Analysis cancelled"));
}

#[test]
fn an_outdated_review_says_so_where_its_age_would_be() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = model(folder.path(), 0);
    model.dispatch(Command::OpenDemo);
    model.dispatch(Command::StartAnalysis);
    model.tick(UnixMillis(60_000));
    assert_eq!(row(&model, DEMO).aside, "now");
    assert!(model.tick(UnixMillis(60_000 + 3 * 60 * 60_000)), "it ages");
    assert_eq!(row(&model, DEMO).aside, "3h");
    let status = std::process::Command::new("git")
        .arg("--git-dir")
        .arg(folder.path().join("demo/project-atlas.git"))
        .args(["update-ref", "refs/heads/update-project-details", "main"])
        .status()
        .expect("git runs");
    assert!(status.success());
    model.dispatch(Command::CheckForUpdates);
    assert_ne!(row(&model, DEMO).aside, "now");
    assert!(["Outdated", "Needs rebase"].contains(&row(&model, DEMO).aside.as_str()));
}

#[test]
fn the_palette_goes_to_the_other_reviews() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = model(folder.path(), 0);
    model.dispatch(Command::OpenDemo);
    open_small_change(&mut model, folder.path());
    let found = |query: &str| -> Vec<PaletteAction> {
        let results = PaletteResults::search(&model.screen(), &model.queue(), query);
        let reviews = results.items.into_iter();
        reviews
            .filter(|item| item.group == "Reviews")
            .map(|item| item.action)
            .collect()
    };
    let demo = row(&model, DEMO).id;
    assert_eq!(
        found(""),
        [PaletteAction::Run(Command::OpenReview(demo))],
        "the open one is not a place to go"
    );
    assert!(matches!(model.screen(), Screen::Review(_)));
}
