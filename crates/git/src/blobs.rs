//! Reads many blobs through one `git cat-file --batch`.

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::Path;
use std::process::{Child, Stdio};

use docket_domain::path::ObjectId;
use docket_domain::source::SourceText;

use crate::GitError;
use crate::command::git;

/// The largest file version Docket loads. A larger one is listed but not shown.
pub const MAX_BLOB_BYTES: u64 = 4 * 1024 * 1024;
/// The most source text one snapshot holds in memory.
const MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;

const COMMAND: &str = "cat-file --batch";

const fn unexpected() -> GitError {
    GitError::UnexpectedOutput { command: COMMAND }
}

/// Ends the process even when reading stops early.
struct Reaped(Child);

impl Drop for Reaped {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

/// The content of `ids`, without those that are missing, not blobs, or too large.
pub(crate) fn read<'a>(
    git_dir: &Path,
    ids: impl IntoIterator<Item = &'a ObjectId>,
) -> Result<BTreeMap<ObjectId, SourceText>, GitError> {
    let mut child = Reaped(
        git(git_dir)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(GitError::Unavailable)?,
    );
    let mut stdin = child.0.stdin.take().ok_or_else(unexpected)?;
    let mut stdout = BufReader::new(child.0.stdout.take().ok_or_else(unexpected)?);
    let mut sources = BTreeMap::new();
    let mut total = 0_u64;
    let mut header = String::new();
    for id in ids {
        if sources.contains_key(id) {
            continue;
        }
        // One question, then its whole answer: neither pipe can fill up while the other waits.
        writeln!(stdin, "{id}").map_err(GitError::Unavailable)?;
        header.clear();
        stdout
            .read_line(&mut header)
            .map_err(GitError::Unavailable)?;
        let mut parts = header.split_whitespace().skip(1);
        let kind = parts.next().ok_or_else(unexpected)?;
        if kind == "missing" {
            continue;
        }
        let size: u64 = parts
            .next()
            .and_then(|size| size.parse().ok())
            .ok_or_else(unexpected)?;
        // The content, then a line break.
        let mut content = stdout.by_ref().take(size + 1);
        if kind == "blob" && size <= MAX_BLOB_BYTES && total + size <= MAX_TOTAL_BYTES {
            let mut bytes = Vec::new();
            content
                .read_to_end(&mut bytes)
                .map_err(GitError::Unavailable)?;
            if bytes.pop() != Some(b'\n') || bytes.len() as u64 != size {
                return Err(unexpected());
            }
            total += size;
            sources.insert(id.clone(), SourceText::new(bytes));
        } else {
            std::io::copy(&mut content, &mut std::io::sink()).map_err(GitError::Unavailable)?;
        }
    }
    Ok(sources)
}
