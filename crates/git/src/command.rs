//! Runs `git` with a clean environment and bounded output.

use std::ffi::OsStr;
use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// The most output Docket reads from one command.
const MAX_OUTPUT_BYTES: u64 = 64 * 1024 * 1024;
/// How long one command may take.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Reading the repository failed. The messages name commands, never paths or file contents.
#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("the folder is not a Git repository, or can't be read")]
    NotARepository,
    #[error("git could not be run")]
    Unavailable(#[source] io::Error),
    #[error("git {command} failed")]
    Failed { command: &'static str },
    #[error("git {command} took longer than {} seconds", TIMEOUT.as_secs())]
    TimedOut { command: &'static str },
    #[error("git {command} produced more output than Docket reads")]
    TooMuchOutput { command: &'static str },
    #[error("no commit goes by that name")]
    UnknownRevision,
    #[error("the two commits share no history")]
    NoCommonAncestor,
    #[error("the change touches {count} files; Docket reviews at most {limit}")]
    TooManyFiles { count: usize, limit: usize },
    #[error("a changed file's name is not valid UTF-8")]
    NonUtf8Path,
    #[error("git {command} answered in a form Docket doesn't understand")]
    UnexpectedOutput { command: &'static str },
}

/// `git` for one repository, with settings no repository can override.
pub(crate) fn git(git_dir: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .arg("--git-dir")
        .arg(git_dir)
        .args([
            "--no-pager",
            "--no-replace-objects",
            "--literal-pathspecs",
            // Settings that could start a program or hide a change.
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.attributesFile=/dev/null",
        ])
        // With `--git-dir` alone, Git would take the current folder for a work tree.
        .current_dir(git_dir)
        .env_clear();
    // Inherited GIT_* variables would redirect the command to another repository.
    for name in ["PATH", "HOME", "XDG_CONFIG_HOME", "DEVELOPER_DIR", "TMPDIR"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
        .env("LC_ALL", "C")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        // A partial clone must fail instead of fetching.
        .env("GIT_NO_LAZY_FETCH", "1")
        .stderr(Stdio::null());
    command
}

/// Runs `git name arguments` and returns its output, or an error if it fails, is too slow or
/// writes too much.
pub(crate) fn run(
    git_dir: &Path,
    name: &'static str,
    configure: impl FnOnce(&mut Command),
) -> Result<Vec<u8>, GitError> {
    let (output, success) = run_with_status(git_dir, name, configure)?;
    if success {
        Ok(output)
    } else {
        Err(GitError::Failed { command: name })
    }
}

pub(crate) fn run_with_status(
    git_dir: &Path,
    name: &'static str,
    configure: impl FnOnce(&mut Command),
) -> Result<(Vec<u8>, bool), GitError> {
    let mut command = git(git_dir);
    command.arg(name);
    configure(&mut command);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(GitError::Unavailable)?;
    let Some(stdout) = child.stdout.take() else {
        return Err(GitError::UnexpectedOutput { command: name });
    };
    let (sender, receiver) = mpsc::channel();
    let reader = thread::spawn(move || {
        let mut output = Vec::new();
        let result = stdout
            .take(MAX_OUTPUT_BYTES + 1)
            .read_to_end(&mut output)
            .map(|_| output);
        // The receiver is gone only after a timeout, when nobody wants the output.
        sender.send(result).ok();
    });
    let answer = receiver.recv_timeout(TIMEOUT);
    let stop = |child: &mut std::process::Child| {
        child.kill().ok();
        child.wait().ok();
    };
    let Ok(output) = answer else {
        stop(&mut child);
        return Err(GitError::TimedOut { command: name });
    };
    reader.join().ok();
    let output = output.map_err(GitError::Unavailable)?;
    if output.len() as u64 > MAX_OUTPUT_BYTES {
        stop(&mut child);
        return Err(GitError::TooMuchOutput { command: name });
    }
    // Its output is closed, so it is exiting.
    let status = child.wait().map_err(GitError::Unavailable)?;
    Ok((output, status.success()))
}

/// The output as one trimmed line of text.
pub(crate) fn line(output: &[u8]) -> Option<&str> {
    std::str::from_utf8(output).ok().map(str::trim_end)
}

/// Adds `arguments`, after an `--end-of-options` that keeps a revision from being read as a flag.
pub(crate) fn revisions<I: AsRef<OsStr>>(
    command: &mut Command,
    arguments: impl IntoIterator<Item = I>,
) {
    command.arg("--end-of-options").args(arguments);
}
