//! Reads the hunk headers of `git diff-tree --patch`. Only positions are kept: the text itself
//! comes from the blobs.

use docket_domain::snapshot::HunkRange;

use crate::GitError;

/// What a patch says about one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FilePatch {
    pub(crate) hunks: Vec<HunkRange>,
    pub(crate) additions: u32,
    pub(crate) deletions: u32,
    pub(crate) binary: bool,
}

const fn unexpected() -> GitError {
    GitError::UnexpectedOutput {
        command: "diff-tree --patch",
    }
}

/// One entry per `diff --git` section, in order. A hunk's body is skipped by its line counts, so
/// file content that looks like a header can't be mistaken for one.
pub(crate) fn parse(output: &[u8]) -> Result<Vec<FilePatch>, GitError> {
    let mut files: Vec<FilePatch> = Vec::new();
    let mut lines = output.split(|byte| *byte == b'\n');
    while let Some(line) = lines.next() {
        if line.starts_with(b"diff --git ") {
            files.push(FilePatch::default());
        } else if line.starts_with(b"@@ -") {
            let file = files.last_mut().ok_or_else(unexpected)?;
            let hunk = std::str::from_utf8(line.split(|byte| *byte == b'@').nth(2).unwrap_or(b""))
                .ok()
                .and_then(parse_ranges)
                .ok_or_else(unexpected)?;
            let (mut old_left, mut new_left) = (hunk.old_count, hunk.new_count);
            while old_left > 0 || new_left > 0 {
                match lines.next().and_then(|body| body.first()) {
                    Some(b' ') => {
                        old_left = old_left.checked_sub(1).ok_or_else(unexpected)?;
                        new_left = new_left.checked_sub(1).ok_or_else(unexpected)?;
                    }
                    Some(b'-') => {
                        old_left = old_left.checked_sub(1).ok_or_else(unexpected)?;
                        file.deletions += 1;
                    }
                    Some(b'+') => {
                        new_left = new_left.checked_sub(1).ok_or_else(unexpected)?;
                        file.additions += 1;
                    }
                    // "\ No newline at end of file"
                    Some(b'\\') => {}
                    _ => return Err(unexpected()),
                }
            }
            file.hunks.push(hunk);
        } else if line.starts_with(b"Binary files ") {
            files.last_mut().ok_or_else(unexpected)?.binary = true;
        }
    }
    Ok(files)
}

/// Parses ` -1,4 +1,5 `. A missing count means one.
fn parse_ranges(text: &str) -> Option<HunkRange> {
    let (old, new) = text.trim().split_once(' ')?;
    let range = |text: &str| -> Option<(u32, u32)> {
        match text.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((text.parse().ok()?, 1)),
        }
    };
    let (old_start, old_count) = range(old.strip_prefix('-')?)?;
    let (new_start, new_count) = range(new.strip_prefix('+')?)?;
    Some(HunkRange {
        old_start,
        old_count,
        new_start,
        new_count,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::parse;

    #[test]
    fn content_that_looks_like_a_header_is_not_one() {
        let patch = b"diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,2 +1,3 @@ fn main\n \
diff --git a/y b/y\n-Binary files differ\n+@@ -9,9 +9,9 @@\n+diff --git\n\\ No newline at end of file\n";
        let files = parse(patch).expect("valid");
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].additions, files[0].deletions), (2, 1));
        assert_eq!(files[0].hunks.len(), 1);
        assert!(!files[0].binary);
    }

    #[test]
    fn a_truncated_hunk_is_an_error() {
        assert!(parse(b"diff --git a/x b/x\n@@ -1,2 +1,2 @@\n a\n").is_err());
    }

    proptest! {
        #[test]
        fn prop_arbitrary_input_never_panics(input in "(diff --git x|@@ -[0-9]{1,11},[0-9] \\+1 @@|[ +-]a|\\\\|\n){0,30}") {
            parse(input.as_bytes()).ok();
        }
    }
}
