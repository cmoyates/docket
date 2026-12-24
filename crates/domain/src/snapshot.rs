//! The immutable input of a review: two commits and the files that differ between them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::anchor::Side;
use crate::digest::ContentDigest;
use crate::path::{ObjectId, RepoPath};
use crate::text::Name;
use crate::time::UnixMillis;

/// Which repository a review is about. The display name is for people; it is never logged.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RepositoryRef {
    /// A digest of the canonical local path, so a repository has one identity on this machine.
    pub identity: ContentDigest,
    pub display_name: Name,
}

/// What happened to a file between base and head.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    /// The kind of entry changed, such as a file that became a symbolic link.
    TypeChanged,
}

/// Where one hunk is. A count of zero means the hunk has no lines on that side; its start is then
/// the line after which the change applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HunkRange {
    pub old_start: u32,
    pub old_count: u32,
    pub new_start: u32,
    pub new_count: u32,
}

impl HunkRange {
    pub const fn contains(self, side: Side, line: u32) -> bool {
        let (start, count) = match side {
            Side::Old => (self.old_start, self.old_count),
            Side::New => (self.new_start, self.new_count),
        };
        line >= start && line - start < count
    }
}

/// One file of a snapshot's manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChangedFile {
    /// Absent for an added file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_path: Option<RepoPath>,
    /// Absent for a deleted file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_path: Option<RepoPath>,
    pub status: FileStatus,
    pub binary: bool,
    /// The only differences are in whitespace.
    pub whitespace_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_blob: Option<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_blob: Option<ObjectId>,
    pub additions: u32,
    pub deletions: u32,
    /// Changed regions with three lines of context, as Git reports them.
    pub hunks: Vec<HunkRange>,
}

impl ChangedFile {
    pub const fn path(&self, side: Side) -> Option<&RepoPath> {
        match side {
            Side::Old => self.old_path.as_ref(),
            Side::New => self.new_path.as_ref(),
        }
    }

    pub const fn blob(&self, side: Side) -> Option<&ObjectId> {
        match side {
            Side::Old => self.old_blob.as_ref(),
            Side::New => self.new_blob.as_ref(),
        }
    }

    /// The path to show: the new one, or the old one for a deleted file.
    pub fn display_path(&self) -> &str {
        self.new_path
            .as_ref()
            .or(self.old_path.as_ref())
            .map_or("", RepoPath::as_str)
    }
}

/// Two commits and everything that differs between them, fixed when the review locks its inputs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewSnapshot {
    pub repository: RepositoryRef,
    /// The commit the change is compared with: the merge base of the target branch and the head.
    pub base: ObjectId,
    pub head: ObjectId,
    pub files: Vec<ChangedFile>,
    pub created_at: UnixMillis,
}

impl ReviewSnapshot {
    /// Identifies the inputs: equal for the same repository, commits and changes, whenever the
    /// snapshot was taken.
    pub fn fingerprint(&self) -> ContentDigest {
        let mut fields = vec![
            self.repository.identity.as_str(),
            self.base.as_str(),
            self.head.as_str(),
        ];
        for file in &self.files {
            for side in [Side::Old, Side::New] {
                fields.push(file.path(side).map_or("", RepoPath::as_str));
                fields.push(file.blob(side).map_or("", ObjectId::as_str));
            }
        }
        ContentDigest::of_fields(fields)
    }

    /// The changed file with `path` on `side`.
    pub fn file(&self, side: Side, path: &RepoPath) -> Option<&ChangedFile> {
        self.files.iter().find(|file| file.path(side) == Some(path))
    }

    pub const fn commit(&self, side: Side) -> &ObjectId {
        match side {
            Side::Old => &self.base,
            Side::New => &self.head,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::HunkRange;
    use crate::anchor::Side;

    #[test]
    fn a_hunk_contains_only_lines_of_its_side() {
        let hunk = HunkRange {
            old_start: 10,
            old_count: 0,
            new_start: 11,
            new_count: 2,
        };
        assert!(
            !hunk.contains(Side::Old, 10),
            "a pure addition has no old lines"
        );
        assert!(hunk.contains(Side::New, 11) && hunk.contains(Side::New, 12));
        assert!(!hunk.contains(Side::New, 13));
    }
}
