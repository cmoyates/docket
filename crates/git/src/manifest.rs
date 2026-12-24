//! Parses `git diff-tree --raw -z`: which files changed, and between which blobs.

use docket_domain::path::{ObjectId, RepoPath};
use docket_domain::snapshot::FileStatus;

use crate::GitError;

const COMMAND: &str = "diff-tree --raw";
/// The mode of a submodule. Its object is a commit in another repository, not a blob here.
const GITLINK_MODE: &str = "160000";

/// One changed file, before its content is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RawChange {
    pub(crate) status: FileStatus,
    pub(crate) old_path: Option<RepoPath>,
    pub(crate) new_path: Option<RepoPath>,
    pub(crate) old_blob: Option<ObjectId>,
    pub(crate) new_blob: Option<ObjectId>,
    pub(crate) is_submodule: bool,
}

const fn unexpected() -> GitError {
    GitError::UnexpectedOutput { command: COMMAND }
}

/// Parses records of the form `:oldmode newmode oldid newid status NUL path NUL [path NUL]`.
pub(crate) fn parse(output: &[u8]) -> Result<Vec<RawChange>, GitError> {
    let mut fields = output.split(|byte| *byte == 0);
    let mut changes = Vec::new();
    while let Some(header) = fields.next() {
        if header.is_empty() {
            continue;
        }
        let header = std::str::from_utf8(header).map_err(|_| unexpected())?;
        let mut parts = header.strip_prefix(':').ok_or_else(unexpected)?.split(' ');
        let mut part = || parts.next().ok_or_else(unexpected);
        let (old_mode, new_mode) = (part()?, part()?);
        let (old_id, new_id) = (part()?, part()?);
        let status = match part()?.bytes().next() {
            Some(b'A') => FileStatus::Added,
            Some(b'M') => FileStatus::Modified,
            Some(b'D') => FileStatus::Deleted,
            Some(b'R') => FileStatus::Renamed,
            Some(b'C') => FileStatus::Copied,
            Some(b'T') => FileStatus::TypeChanged,
            _ => return Err(unexpected()),
        };
        let mut path = || {
            let bytes = fields.next().ok_or_else(unexpected)?;
            let text = std::str::from_utf8(bytes).map_err(|_| GitError::NonUtf8Path)?;
            RepoPath::new(text).map_err(|_| unexpected())
        };
        let first = path()?;
        let (old_path, new_path) = match status {
            FileStatus::Added => (None, Some(first)),
            FileStatus::Deleted => (Some(first), None),
            FileStatus::Modified | FileStatus::TypeChanged => (Some(first.clone()), Some(first)),
            FileStatus::Renamed | FileStatus::Copied => (Some(first), Some(path()?)),
        };
        let blob = |mode: &str, id: &str| {
            let is_absent = id.bytes().all(|byte| byte == b'0');
            if is_absent || mode == GITLINK_MODE {
                return Ok(None);
            }
            ObjectId::new(id).map(Some).map_err(|_| unexpected())
        };
        changes.push(RawChange {
            status,
            old_path,
            new_path,
            old_blob: blob(old_mode, old_id)?,
            new_blob: blob(new_mode, new_id)?,
            is_submodule: old_mode == GITLINK_MODE || new_mode == GITLINK_MODE,
        });
    }
    Ok(changes)
}
