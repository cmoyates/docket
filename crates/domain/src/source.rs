//! A file version's bytes, indexed by line.

use std::borrow::Cow;
use std::sync::Arc;

use crate::anchor::LineRange;
use crate::digest::ContentDigest;

/// The bytes of one blob. Cloning shares them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceText {
    bytes: Arc<[u8]>,
    /// The offset at which each line starts.
    line_starts: Arc<[usize]>,
}

impl SourceText {
    pub fn new(bytes: impl Into<Arc<[u8]>>) -> Self {
        let bytes: Arc<[u8]> = bytes.into();
        let after_breaks = bytes
            .iter()
            .enumerate()
            .filter(|(_, byte)| **byte == b'\n')
            .map(|(offset, _)| offset + 1);
        let line_starts = std::iter::once(0)
            .chain(after_breaks)
            .filter(|start| *start < bytes.len())
            .collect();
        Self { bytes, line_starts }
    }

    /// The number of lines. A final line break does not start another line.
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The whole text. Bytes that aren't UTF-8 become replacement characters.
    pub fn to_text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.bytes)
    }

    /// The bytes of `lines`, with their line breaks, or `None` if the file is shorter.
    pub fn line_bytes(&self, lines: LineRange) -> Option<&[u8]> {
        let first = usize::try_from(lines.start()).ok()?.checked_sub(1)?;
        let last = usize::try_from(lines.end()).ok()?;
        if last > self.line_count() {
            return None;
        }
        let start = *self.line_starts.get(first)?;
        let end = self
            .line_starts
            .get(last)
            .copied()
            .unwrap_or(self.bytes.len());
        self.bytes.get(start..end)
    }

    /// The text of `lines` without the last line break.
    pub fn excerpt(&self, lines: LineRange) -> Option<Cow<'_, str>> {
        let bytes = self.line_bytes(lines)?;
        Some(String::from_utf8_lossy(
            bytes.strip_suffix(b"\n").unwrap_or(bytes),
        ))
    }

    /// The digest of the exact bytes of `lines`.
    pub fn line_digest(&self, lines: LineRange) -> Option<ContentDigest> {
        self.line_bytes(lines).map(ContentDigest::of_bytes)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::SourceText;
    use crate::anchor::LineRange;

    fn lines(start: u32, end: u32) -> LineRange {
        LineRange::new(start, end).expect("valid range")
    }

    #[test]
    fn a_final_line_break_does_not_add_a_line() {
        assert_eq!(SourceText::new(*b"a\nb\n").line_count(), 2);
        assert_eq!(SourceText::new(*b"a\nb").line_count(), 2);
        assert_eq!(SourceText::new(*b"").line_count(), 0);
        assert_eq!(SourceText::new(*b"\n\n").line_count(), 2);
    }

    #[test]
    fn excerpts_stop_at_the_end_of_the_file() {
        let source = SourceText::new(*b"one\ntwo\nthree");
        assert_eq!(source.excerpt(lines(2, 3)).as_deref(), Some("two\nthree"));
        assert_eq!(source.excerpt(lines(3, 4)), None);
    }

    proptest! {
        #[test]
        fn prop_lines_partition_the_bytes(bytes in proptest::collection::vec(
            prop_oneof![Just(b'\n'), any::<u8>()], 0..200)) {
            let source = SourceText::new(bytes.clone());
            let mut joined = Vec::new();
            for line in 1..=u32::try_from(source.line_count()).expect("small") {
                joined.extend_from_slice(source.line_bytes(lines(line, line)).expect("exists"));
            }
            prop_assert_eq!(joined, bytes);
        }
    }
}
