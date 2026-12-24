//! The fixture's commit IDs never change by accident, on any machine.

use std::process::Command;

use docket_fixtures::auth_regression;

#[test]
fn builds_the_same_commits_every_time() {
    let directory = tempfile::tempdir().expect("temporary directory");
    auth_regression::build(directory.path()).expect("builds");
    auth_regression::build(directory.path()).expect("builds again over itself");

    let branch = |name: &str| {
        let output = Command::new("git")
            .arg("--git-dir")
            .arg(directory.path())
            .args(["rev-parse", name])
            .output()
            .expect("git runs");
        String::from_utf8(output.stdout)
            .expect("UTF-8")
            .trim()
            .to_owned()
    };
    assert_eq!(
        [
            branch(auth_regression::BASE_BRANCH),
            branch(auth_regression::HEAD_BRANCH),
            branch(auth_regression::REWRITTEN_BRANCH),
        ],
        [
            auth_regression::BASE_SHA,
            auth_regression::HEAD_SHA,
            auth_regression::REWRITTEN_SHA,
        ]
    );
}
