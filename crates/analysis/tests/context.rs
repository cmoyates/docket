//! What a provider gets to see of the fixture.

use docket_analysis::{REDACTED, select};
use docket_domain::orchestrator::Withheld;
use docket_domain::time::UnixMillis;
use docket_fixtures::{RepositoryBuilder, TreeFile, auth_regression};
use docket_git::Repository;

#[cfg(test)]
mod support {
    use docket_analysis::ProviderContext;

    use super::*;

    /// What is shared of a change to one file.
    pub(super) fn context_for(path: &str, before: &str, after: &str) -> ProviderContext {
        let directory = tempfile::tempdir().expect("temporary directory");
        let mut repository = RepositoryBuilder::create(directory.path()).expect("creates");
        let mut commit = |parent: Option<&str>, text: &str| {
            let content = text.as_bytes();
            repository
                .commit("change", parent, &[TreeFile { path, content }])
                .expect("commits")
        };
        let base = commit(None, before);
        let head = commit(Some(&base), after);
        let change = Repository::open(directory.path())
            .expect("opens")
            .snapshot(&base, &head, UnixMillis(0))
            .expect("snapshots");
        select(&change)
    }
}

#[test]
fn only_changed_regions_are_shared() {
    let directory = tempfile::tempdir().expect("temporary directory");
    auth_regression::build(directory.path()).expect("builds");
    let change = Repository::open(directory.path())
        .expect("opens")
        .snapshot(
            auth_regression::BASE_BRANCH,
            auth_regression::HEAD_BRANCH,
            UnixMillis(0),
        )
        .expect("snapshots");
    let context = select(&change);
    let withheld: Vec<Option<Withheld>> = context.files.iter().map(|file| file.withheld).collect();
    assert_eq!(
        withheld,
        [
            Some(Withheld::Binary),
            None,
            None,
            None,
            Some(Withheld::WhitespaceOnly),
            None,
            None
        ]
    );
    let text = format!("{context:?}");
    assert!(text.contains("requireSession(context.session, context.now);"));
    assert!(
        !text.contains("import type { Project, ProjectStore }"),
        "unchanged lines outside the hunks stay here"
    );
    assert_eq!(context.redacted_lines, 0);
}

#[test]
fn secrets_never_reach_a_provider() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let mut repository = RepositoryBuilder::create(directory.path()).expect("creates");
    let base = repository.commit("base", None, &[]).expect("commits");
    let token = format!("ghp_{}", "x9Y8".repeat(9));
    let config = format!("const region = \"eu\";\nconst token = \"{token}\";\n");
    // Assembled here so that this file doesn't hold what secret scanners look for.
    let key = format!(
        "-----{} PRIVATE KEY-----\nMIIabc\nabcdef\n-----{} PRIVATE KEY-----\n",
        "BEGIN", "END"
    );
    let file = |path, content| TreeFile { path, content };
    let head = repository
        .commit(
            "head",
            Some(&base),
            &[
                file(
                    ".env",
                    b"DATABASE_URL=postgres://user:pw@host/db\n".as_slice(),
                ),
                file("config.ts", config.as_bytes()),
                file("notes.md", key.as_bytes()),
            ],
        )
        .expect("commits");
    let change = Repository::open(directory.path())
        .expect("opens")
        .snapshot(&base, &head, UnixMillis(0))
        .expect("snapshots");
    let context = select(&change);
    let text = format!("{context:?}");
    for secret in ["postgres://", token.as_str(), "MIIabc"] {
        assert!(!text.contains(secret), "{secret}");
    }
    assert!(text.contains("const region"), "the rest is still there");
    assert!(text.contains(REDACTED));
    assert_eq!(context.redacted_lines, 5);
    assert_eq!(context.files[0].withheld, Some(Withheld::Credentials));
}

#[test]
fn a_change_inside_a_private_key_shares_none_of_it() {
    let body: Vec<String> = (0..20).map(|line| format!("MIIkeybody{line:02}")).collect();
    let file = |body: &[String]| {
        let key = body.join("\n");
        let (begin, end) = ("BEGIN", "END");
        format!("-----{begin} PRIVATE KEY-----\n{key}\n-----{end} PRIVATE KEY-----\nafter\n")
    };
    let mut changed = body.clone();
    changed[10] = "MIIkeybodyXX".to_owned();
    let context = support::context_for("notes.md", &file(&body), &file(&changed));
    assert_eq!(context.files[0].hunks.len(), 1);
    assert!(!format!("{context:?}").contains("MIIkeybody"));
    // Seven lines on each side: the changed one and its context.
    assert_eq!(context.redacted_lines, 14);
}

#[test]
fn a_key_that_never_ends_does_not_hide_the_rest_of_the_file() {
    let file = |last: &str| {
        let filler = "ordinary\n".repeat(1_000);
        format!("-----{} PRIVATE KEY-----\n{filler}{last}\n", "BEGIN")
    };
    let context = support::context_for("notes.md", &file("one"), &file("two"));
    assert_eq!(context.redacted_lines, 0);
}

#[test]
fn indentation_is_shared_where_it_means_something() {
    let before = "def pay(user):\n    if user.admin:\n        audit(user)\n        refund(user)\n";
    let after = "def pay(user):\n    if user.admin:\n        audit(user)\n    refund(user)\n";
    for (path, withheld) in [
        ("pay.py", None),
        ("deploy.yaml", None),
        ("Makefile", None),
        ("unknown.xyz", None),
        ("pay.ts", Some(Withheld::WhitespaceOnly)),
    ] {
        let context = support::context_for(path, before, after);
        assert_eq!(context.files[0].withheld, withheld, "{path}");
    }
}
