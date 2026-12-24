//! Where in a snapshot something is: an exact blob, side and line range, never a path alone.

use std::num::NonZeroU32;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::path::{ObjectId, RepoPath};

/// Which version of a changed file: before the change, or after it.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Old,
    New,
}

impl Side {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Old => "old",
            Self::New => "new",
        }
    }
}

/// An inclusive, 1-based range of lines.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "RawLineRange", into = "RawLineRange")]
#[schemars(with = "RawLineRange")]
pub struct LineRange {
    start: NonZeroU32,
    end: NonZeroU32,
}

#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(rename = "LineRange")]
struct RawLineRange {
    #[schemars(range(min = 1, max = 4_294_967_295_u32))]
    start_line: u32,
    /// Not before `startLine`.
    #[schemars(range(min = 1, max = 4_294_967_295_u32))]
    end_line: u32,
}

/// The numbers are not a line range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("lines count from 1, and a range can't end before it starts")]
pub struct InvalidLineRange;

impl LineRange {
    pub fn new(start: u32, end: u32) -> Result<Self, InvalidLineRange> {
        match (NonZeroU32::new(start), NonZeroU32::new(end)) {
            (Some(start), Some(end)) if start <= end => Ok(Self { start, end }),
            _ => Err(InvalidLineRange),
        }
    }

    pub const fn start(self) -> u32 {
        self.start.get()
    }

    pub const fn end(self) -> u32 {
        self.end.get()
    }

    /// How many lines the range covers, at least one.
    pub const fn line_count(self) -> u32 {
        (self.end.get() - self.start.get()).saturating_add(1)
    }

    pub const fn contains(self, line: u32) -> bool {
        self.start.get() <= line && line <= self.end.get()
    }
}

impl TryFrom<RawLineRange> for LineRange {
    type Error = InvalidLineRange;

    fn try_from(raw: RawLineRange) -> Result<Self, Self::Error> {
        Self::new(raw.start_line, raw.end_line)
    }
}

impl From<LineRange> for RawLineRange {
    fn from(range: LineRange) -> Self {
        Self {
            start_line: range.start(),
            end_line: range.end(),
        }
    }
}

/// How well an anchor matches the source it points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AnchorPrecision {
    /// The lines exist, and match the quote when one was given.
    Exact,
    /// The lines exist, but their text differs from what was quoted.
    Approximate,
}

/// A place in one snapshot, pinned to a blob. The blob's bytes can't change, so neither can what
/// the anchor points at.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeAnchor {
    pub path: RepoPath,
    pub side: Side,
    /// The base commit for [`Side::Old`], the head commit for [`Side::New`].
    pub commit: ObjectId,
    pub blob: ObjectId,
    pub lines: LineRange,
    pub precision: AnchorPrecision,
}

/// What became of an anchor in a later snapshot of the same review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnchorState {
    /// The later snapshot has the same blob on the same side, so the anchor still holds.
    Current,
    /// The file changed. The anchor still describes the older snapshot, and nothing newer.
    Stale,
    /// The later snapshot has no such file on that side.
    Unmapped,
}

#[cfg(test)]
mod tests {
    use super::{InvalidLineRange, LineRange};

    #[test]
    fn a_range_is_one_based_and_ordered() {
        assert_eq!(LineRange::new(0, 1), Err(InvalidLineRange));
        assert_eq!(LineRange::new(5, 4), Err(InvalidLineRange));
        let range = LineRange::new(4, 6).expect("valid");
        assert_eq!(range.line_count(), 3);
        assert!(range.contains(4) && range.contains(6) && !range.contains(7));
    }

    #[test]
    fn decoding_applies_the_same_rules() {
        let decode = serde_json::from_str::<LineRange>;
        assert!(decode(r#"{"startLine":1,"endLine":1}"#).is_ok());
        assert!(decode(r#"{"startLine":2,"endLine":1}"#).is_err());
        assert!(decode(r#"{"startLine":1,"endLine":1,"extra":0}"#).is_err());
    }
}
