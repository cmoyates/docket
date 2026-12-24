//! A pull request that quietly drops an ownership check. See
//! `fixtures/repositories/auth-regression/README.md` for what it contains and why.

use std::path::Path;

use crate::{FixtureError, RepositoryBuilder, TreeFile};

/// The branch the change targets.
pub const BASE_BRANCH: &str = "main";
/// The change under review.
pub const HEAD_BRANCH: &str = "update-project-details";
/// The change after a force-push.
pub const REWRITTEN_BRANCH: &str = "update-project-details-rewritten";

/// The commits' SHAs, the same on every machine.
pub const BASE_SHA: &str = "53f616446c0ae68eea7829072671830085962f51";
pub const HEAD_SHA: &str = "c403afba81b75b9d326418e0aed7b6f1a39d98df";
pub const REWRITTEN_SHA: &str = "56bff907d913c1565c2c3a50c53f2795ac66adfe";

macro_rules! source {
    ($version:literal, $path:literal) => {
        TreeFile {
            path: $path,
            content: include_bytes!(concat!(
                "../../../fixtures/repositories/auth-regression/",
                $version,
                "/",
                $path,
                ".fixture"
            )),
        }
    };
}

const LOGO_BEFORE: TreeFile<'static> = TreeFile {
    path: "assets/logo.bin",
    content: b"\x00DOCKET\x00\x01\x02\x03",
};
const LOGO_AFTER: TreeFile<'static> = TreeFile {
    path: "assets/logo.bin",
    content: b"\x00DOCKET\x00\x04\x05\x06\x07",
};
const OWNERSHIP: TreeFile<'static> = source!("base", "src/auth/ownership.ts");
const STORE: TreeFile<'static> = source!("base", "src/api/store.ts");

/// Builds the repository at `git_dir`. Building it again changes nothing.
pub fn build(git_dir: &Path) -> Result<(), FixtureError> {
    let mut repository = RepositoryBuilder::create(git_dir)?;
    let base = repository.commit(
        "Projects API with ownership checks",
        None,
        &[
            LOGO_BEFORE,
            source!("base", "docs/api.md"),
            source!("base", "src/api/legacy.ts"),
            source!("base", "src/api/projects.ts"),
            STORE,
            OWNERSHIP,
            source!("base", "src/auth/session.ts"),
            source!("base", "src/util/format.ts"),
            source!("base", "test/projects.test.ts"),
        ],
    )?;
    let head_with = |projects| {
        [
            LOGO_AFTER,
            source!("head", "docs/projects-api.md"),
            projects,
            STORE,
            OWNERSHIP,
            source!("head", "src/auth/session.ts"),
            source!("head", "src/util/format.ts"),
            source!("head", "test/projects.test.ts"),
        ]
    };
    let message = "Let updateProject change the description";
    let head = repository.commit(
        message,
        Some(&base),
        &head_with(source!("head", "src/api/projects.ts")),
    )?;
    let rewritten = repository.commit(
        message,
        Some(&base),
        &head_with(source!("rewritten", "src/api/projects.ts")),
    )?;
    repository.set_branch(BASE_BRANCH, &base)?;
    repository.set_branch(HEAD_BRANCH, &head)?;
    repository.set_branch(REWRITTEN_BRANCH, &rewritten)
}
