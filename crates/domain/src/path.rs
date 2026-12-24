//! Repository-relative paths and Git object names.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The longest repository path Docket accepts, in bytes.
pub const MAX_PATH_LENGTH: usize = 4096;

/// A `/`-separated path inside a repository. It can't be absolute or climb out with `..`, so
/// joining it to a repository root stays inside the root (symbolic links aside).
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("minLength" = 1, "maxLength" = 4096, "pattern" = r"^(?!/)(?!(?:[\s\S]*/)?\.{0,2}(?:/|$))[^\u0000]+$"))]
pub struct RepoPath(String);

/// Why text is not a repository path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidRepoPath {
    #[error("a repository path can't be empty")]
    Empty,
    #[error("a repository path is at most {MAX_PATH_LENGTH} bytes")]
    TooLong,
    #[error("a repository path is relative")]
    Absolute,
    #[error("a repository path has no empty, '.' or '..' segment")]
    UnsafeSegment,
    #[error("a repository path has no NUL character")]
    Nul,
}

impl RepoPath {
    pub fn new(text: impl Into<String>) -> Result<Self, InvalidRepoPath> {
        let text = text.into();
        if text.is_empty() {
            return Err(InvalidRepoPath::Empty);
        }
        if text.len() > MAX_PATH_LENGTH {
            return Err(InvalidRepoPath::TooLong);
        }
        if text.starts_with('/') {
            return Err(InvalidRepoPath::Absolute);
        }
        if text.contains('\0') {
            return Err(InvalidRepoPath::Nul);
        }
        if text
            .split('/')
            .any(|segment| matches!(segment, "" | "." | ".."))
        {
            return Err(InvalidRepoPath::UnsafeSegment);
        }
        Ok(Self(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The last segment.
    pub fn file_name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }

    /// The text after the file name's last dot, if there is one.
    pub fn extension(&self) -> Option<&str> {
        let (stem, extension) = self.file_name().rsplit_once('.')?;
        (!stem.is_empty()).then_some(extension)
    }
}

impl TryFrom<String> for RepoPath {
    type Error = InvalidRepoPath;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::new(text)
    }
}

impl From<RepoPath> for String {
    fn from(path: RepoPath) -> Self {
        path.0
    }
}

impl fmt::Display for RepoPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A full Git object name: 40 (SHA-1) or 64 (SHA-256) lowercase hexadecimal characters.
/// Abbreviations are refused, because they can become ambiguous.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = r"^([0-9a-f]{40}|[0-9a-f]{64})$"))]
pub struct ObjectId(String);

/// The text is not a full Git object name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a Git object name is 40 or 64 lowercase hexadecimal characters")]
pub struct InvalidObjectId;

impl ObjectId {
    pub fn new(text: impl Into<String>) -> Result<Self, InvalidObjectId> {
        let text = text.into();
        let is_hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        if matches!(text.len(), 40 | 64) && text.bytes().all(is_hex) {
            Ok(Self(text))
        } else {
            Err(InvalidObjectId)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Ten characters, for display only.
    pub fn short(&self) -> &str {
        self.0.get(..10).unwrap_or(&self.0)
    }
}

impl TryFrom<String> for ObjectId {
    type Error = InvalidObjectId;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::new(text)
    }
}

impl From<ObjectId> for String {
    fn from(id: ObjectId) -> Self {
        id.0
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{InvalidObjectId, InvalidRepoPath, ObjectId, RepoPath};

    #[test]
    fn refuses_paths_that_leave_the_repository() {
        assert_eq!(RepoPath::new("/etc/passwd"), Err(InvalidRepoPath::Absolute));
        assert_eq!(
            RepoPath::new("src/../../x"),
            Err(InvalidRepoPath::UnsafeSegment)
        );
        assert_eq!(RepoPath::new("src//x"), Err(InvalidRepoPath::UnsafeSegment));
        assert_eq!(RepoPath::new("a\0b"), Err(InvalidRepoPath::Nul));
        assert_eq!(RepoPath::new(""), Err(InvalidRepoPath::Empty));
    }

    #[test]
    fn names_the_file_and_its_extension() {
        let path = RepoPath::new("src/api/projects.test.ts").expect("valid");
        assert_eq!(path.file_name(), "projects.test.ts");
        assert_eq!(path.extension(), Some("ts"));
        assert_eq!(
            RepoPath::new(".gitignore").expect("valid").extension(),
            None
        );
    }

    #[test]
    fn refuses_abbreviated_and_uppercase_object_names() {
        assert_eq!(ObjectId::new("abc123"), Err(InvalidObjectId));
        assert_eq!(ObjectId::new("A".repeat(40)), Err(InvalidObjectId));
        assert!(ObjectId::new("a".repeat(40)).is_ok());
        assert!(ObjectId::new("0".repeat(64)).is_ok());
    }

    proptest! {
        #[test]
        fn prop_accepted_paths_never_climb(text in "[a-z./]{0,24}") {
            if let Ok(path) = RepoPath::new(text) {
                let joined = std::path::Path::new("/root").join(path.as_str());
                prop_assert!(joined.starts_with("/root"));
                prop_assert!(!path.as_str().split('/').any(|segment| segment == ".."));
            }
        }
    }
}
