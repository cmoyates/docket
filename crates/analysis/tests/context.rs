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
        [Some(Withheld::Binary), None, None, None, None, None, None]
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

/// Joining a comment with the line below it disables the line, although only whitespace changed.
#[test]
fn whitespace_changes_are_shared_because_they_can_mean_something() {
    for (path, before, after) in [
        (
            "pay.py",
            "if a:\n    b()\n    c()\n",
            "if a:\n    b()\nc()\n",
        ),
        ("pay.ts", "// note\nguard();\n", "// note guard();\n"),
    ] {
        let context = support::context_for(path, before, after);
        assert_eq!(context.files[0].withheld, None, "{path}");
        assert_eq!(context.files[0].hunks.len(), 1, "{path}");
    }
}

/// Reformatting one file must not use up the space for the changes to another.
#[test]
fn whitespace_changes_come_last_when_space_is_short() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let mut repository = RepositoryBuilder::create(directory.path()).expect("creates");
    let mut commit = |parent: Option<&str>, indent: &str, code: &str| {
        let large = format!("{indent}call();\n").repeat(30_000);
        repository
            .commit(
                "change",
                parent,
                &[
                    TreeFile {
                        path: "a.ts",
                        content: large.as_bytes(),
                    },
                    TreeFile {
                        path: "b.ts",
                        content: code.as_bytes(),
                    },
                ],
            )
            .expect("commits")
    };
    let base = commit(None, "", "one();\n");
    let head = commit(Some(&base), "  ", "two();\n");
    let change = Repository::open(directory.path())
        .expect("opens")
        .snapshot(&base, &head, UnixMillis(0))
        .expect("snapshots");
    let files = select(&change).files;
    let names: Vec<&str> = files
        .iter()
        .filter_map(|file| file.new_path.as_ref())
        .map(docket_domain::path::RepoPath::as_str)
        .collect();
    assert_eq!(names, ["a.ts", "b.ts"], "the order stays");
    assert_eq!(files[1].withheld, None);
}

/// One line can end one block and begin another.
#[test]
fn a_key_that_begins_where_a_certificate_ends_is_hidden() {
    let file = |line: &str| {
        let (begin, end) = ("-----BEGIN", "-----END");
        let body = "MIIkeybody\n".repeat(5);
        format!(
            "{begin} CERTIFICATE-----\nabc\n{end} CERTIFICATE-----{begin} PRIVATE KEY-----\n\
             {body}{line}\n{body}{end} PRIVATE KEY-----\n"
        )
    };
    let context = support::context_for("notes.md", &file("MIIold"), &file("MIInew"));
    assert!(!format!("{context:?}").contains("MII"));
}

#[test]
fn a_long_key_is_hidden_to_its_end() {
    let file = |line: &str| {
        let (begin, end) = ("-----BEGIN", "-----END");
        let body = "MIIkeybody\n".repeat(600);
        format!(
            "{begin} PGP PRIVATE KEY BLOCK-----\n{body}{line}\n{end} PGP PRIVATE KEY BLOCK-----\n"
        )
    };
    let context = support::context_for("notes.md", &file("MIIold"), &file("MIInew"));
    assert!(!format!("{context:?}").contains("MII"));
}
