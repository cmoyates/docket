//! Snapshots of real repositories.

use docket_domain::anchor::{LineRange, Side};
use docket_domain::path::RepoPath;
use docket_domain::snapshot::{ChangedFile, FileStatus};
use docket_domain::time::UnixMillis;
use docket_fixtures::{RepositoryBuilder, TreeFile, auth_regression};
use docket_git::{GitError, LoadedSnapshot, Repository};
use tempfile::TempDir;

const NOW: UnixMillis = UnixMillis(1);

#[cfg(test)]
mod support {
    use super::{
        ChangedFile, LoadedSnapshot, NOW, Repository, RepositoryBuilder, TempDir, TreeFile,
        auth_regression,
    };

    /// A snapshot between two trees.
    pub(super) fn change(
        before: &[(&str, &[u8])],
        after: &[(&str, &[u8])],
    ) -> (TempDir, LoadedSnapshot) {
        let directory = tempfile::tempdir().expect("temporary directory");
        let mut builder = RepositoryBuilder::create(directory.path()).expect("creates");
        let files = |files: &[(&str, &[u8])]| -> Vec<(String, Vec<u8>)> {
            files
                .iter()
                .map(|(path, content)| ((*path).to_owned(), content.to_vec()))
                .collect()
        };
        let mut commit = |files: &[(String, Vec<u8>)], parent: Option<&str>| {
            let tree: Vec<TreeFile<'_>> = files
                .iter()
                .map(|(path, content)| TreeFile { path, content })
                .collect();
            builder.commit("change", parent, &tree).expect("commits")
        };
        let base = commit(&files(before), None);
        let head = commit(&files(after), Some(&base));
        // Git reads a bare repository's attributes from its default branch.
        builder.set_branch("main", &head).expect("sets the branch");
        let loaded = Repository::open(directory.path())
            .expect("opens")
            .snapshot(&base, &head, NOW)
            .expect("snapshots");
        (directory, loaded)
    }

    pub(super) fn auth_regression() -> (TempDir, Repository, LoadedSnapshot) {
        let directory = tempfile::tempdir().expect("temporary directory");
        auth_regression::build(directory.path()).expect("builds");
        let repository = Repository::open(directory.path()).expect("opens");
        let loaded = repository
            .snapshot(
                auth_regression::BASE_BRANCH,
                auth_regression::HEAD_BRANCH,
                NOW,
            )
            .expect("snapshots");
        (directory, repository, loaded)
    }

    pub(super) fn only(loaded: &LoadedSnapshot) -> &ChangedFile {
        assert_eq!(loaded.snapshot.files.len(), 1);
        &loaded.snapshot.files[0]
    }
}

#[test]
fn reads_every_kind_of_change_in_the_fixture() {
    let (_directory, _, loaded) = support::auth_regression();
    let summary: Vec<String> = loaded
        .snapshot
        .files
        .iter()
        .map(|file| {
            format!(
                "{:?} {} +{} -{}{}{}",
                file.status,
                file.display_path(),
                file.additions,
                file.deletions,
                if file.binary { " binary" } else { "" },
                if file.whitespace_only {
                    " whitespace"
                } else {
                    ""
                },
            )
        })
        .collect();
    assert_eq!(
        summary.join("\n"),
        "Modified assets/logo.bin +0 -0 binary\n\
         Renamed docs/projects-api.md +1 -1\n\
         Deleted src/api/legacy.ts +0 -4\n\
         Modified src/api/projects.ts +14 -3\n\
         Modified src/auth/session.ts +6 -6 whitespace\n\
         Modified src/util/format.ts +1 -5\n\
         Modified test/projects.test.ts +5 -4"
    );
    assert_eq!(loaded.snapshot.head.as_str(), auth_regression::HEAD_SHA);
    assert_eq!(loaded.snapshot.base.as_str(), auth_regression::BASE_SHA);
}

#[test]
fn a_line_number_names_the_same_text_as_git_does() {
    let (_directory, _, loaded) = support::auth_regression();
    let path = RepoPath::new("src/api/projects.ts").expect("valid");
    let file = loaded.snapshot.file(Side::New, &path).expect("changed");
    let line = LineRange::new(28, 28).expect("valid");
    let text = |side| {
        loaded
            .source(file, side)
            .and_then(|source| source.excerpt(line))
            .map(std::borrow::Cow::into_owned)
    };
    assert_eq!(
        text(Side::New).as_deref(),
        Some("  requireSession(context.session, context.now);")
    );
    assert_eq!(text(Side::Old), None, "the old file is shorter");
}

#[test]
fn a_force_push_changes_only_the_rewritten_file() {
    let (_directory, repository, before) = support::auth_regression();
    let after = repository
        .snapshot(
            auth_regression::BASE_BRANCH,
            auth_regression::REWRITTEN_BRANCH,
            NOW,
        )
        .expect("snapshots");
    let moved: Vec<&str> = before
        .snapshot
        .files
        .iter()
        .zip(&after.snapshot.files)
        .filter(|(old, new)| old.new_blob != new.new_blob)
        .map(|(old, _)| old.display_path())
        .collect();
    assert_eq!(moved, ["src/api/projects.ts"]);
    assert_ne!(before.snapshot.fingerprint(), after.snapshot.fingerprint());
}

#[test]
fn a_change_cannot_hide_itself_with_gitattributes() {
    let (_directory, loaded) = support::change(
        &[("a.ts", b"safe\n")],
        &[
            ("a.ts", b"evil\n"),
            (".gitattributes", b"*.ts binary -diff\n"),
        ],
    );
    let file = loaded
        .snapshot
        .files
        .iter()
        .find(|file| file.display_path() == "a.ts")
        .expect("listed");
    assert!(!file.binary);
    assert_eq!((file.additions, file.deletions), (1, 1));
}

#[test]
fn unusual_names_and_missing_final_line_breaks_survive() {
    let (_directory, loaded) = support::change(
        &[("a \"b\"\tc/é.txt", b"one\ntwo")],
        &[("a \"b\"\tc/é.txt", b"one\nthree")],
    );
    let file = support::only(&loaded);
    assert_eq!(file.display_path(), "a \"b\"\tc/é.txt");
    assert_eq!((file.additions, file.deletions), (1, 1));
}

#[test]
fn an_added_file_has_no_old_side() {
    let (_directory, loaded) = support::change(&[], &[("new.txt", b"x\n")]);
    let file = support::only(&loaded);
    assert_eq!(file.status, FileStatus::Added);
    assert_eq!((&file.old_path, &file.old_blob), (&None, &None));
}

#[test]
fn errors_name_the_problem() {
    let (_directory, repository, _) = support::auth_regression();
    assert!(matches!(
        repository.resolve_commit("no-such-branch"),
        Err(GitError::UnknownRevision)
    ));
    assert!(
        matches!(
            repository.resolve_commit("--all"),
            Err(GitError::UnknownRevision)
        ),
        "a revision is never read as a flag"
    );
    let empty = tempfile::tempdir().expect("temporary directory");
    assert!(matches!(
        Repository::open(empty.path()),
        Err(GitError::NotARepository)
    ));
}

#[cfg(test)]
mod properties {
    use docket_domain::anchor::{LineRange, Side};
    use docket_domain::source::SourceText;
    use proptest::prelude::*;

    use super::support;

    fn text() -> impl Strategy<Value = String> {
        proptest::collection::vec("[ab]{0,2}", 0..30).prop_map(|lines| lines.join("\n"))
    }

    fn lines(source: Option<&SourceText>) -> Vec<String> {
        source.map_or_else(Vec::new, |source| {
            (1..=u32::try_from(source.line_count()).expect("small"))
                .filter_map(|line| source.excerpt(LineRange::new(line, line).ok()?))
                .map(std::borrow::Cow::into_owned)
                .collect()
        })
    }

    proptest! {
        // Each case runs several Git processes.
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// The lines outside hunks are the same on both sides, in order: no hunk is misplaced.
        #[test]
        fn prop_hunks_cover_every_difference(before in text(), after in text()) {
            prop_assume!(before != after);
            let (_directory, loaded) = support::change(
                &[("f", before.as_bytes())],
                &[("f", after.as_bytes())],
            );
            let file = support::only(&loaded);
            let outside = |side| -> Vec<String> {
                (1_u32..)
                    .zip(lines(loaded.source(file, side)))
                    .filter(|(line, _)| !file.hunks.iter().any(|hunk| hunk.contains(side, *line)))
                    .map(|(_, text)| text)
                    .collect()
            };
            prop_assert_eq!(outside(Side::Old), outside(Side::New));
        }
    }
}
