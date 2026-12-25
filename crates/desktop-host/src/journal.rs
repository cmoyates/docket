//! The local log: one JSON object a line, in the data folder. It never leaves the machine, and
//! by rule holds no source text, path, title or repository name (`docs/docket/observability.md`).

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;
use std::sync::Mutex;

/// A log larger than this is set aside at the next start, replacing the one set aside before.
const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

/// Sends Docket's events to `folder/docket.log`.
pub fn start_journal(folder: &Path) -> io::Result<()> {
    let file = open(folder)?;
    tracing_subscriber::fmt()
        .json()
        .with_writer(Mutex::new(file))
        .try_init()
        .map_err(io::Error::other)
}

fn open(folder: &Path) -> io::Result<File> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)?;
    let path = folder.join("docket.log");
    if std::fs::metadata(&path).is_ok_and(|metadata| metadata.len() > MAX_LOG_BYTES) {
        std::fs::rename(&path, folder.join("docket.previous.log"))?;
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

#[cfg(test)]
mod tests {
    use super::{MAX_LOG_BYTES, open};

    #[test]
    fn a_full_log_is_set_aside() {
        let folder = tempfile::tempdir().expect("temporary directory");
        let file = open(folder.path()).expect("opens");
        file.set_len(MAX_LOG_BYTES + 1).expect("grows");
        let fresh = open(folder.path()).expect("opens");
        assert_eq!(fresh.metadata().expect("exists").len(), 0);
        assert!(folder.path().join("docket.previous.log").exists());
    }
}
