//! Synthetic repositories with fixed commit IDs, for tests and for the offline demo review.
//!
//! Commits are assembled from Git objects with fixed names and dates, and without reading any Git
//! configuration, so every machine produces the same SHAs.

pub mod auth_regression;

use std::fmt::Write as _;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A fixture repository could not be built.
#[derive(Debug, thiserror::Error)]
pub enum FixtureError {
    #[error("git could not be run")]
    Git(#[from] io::Error),
    #[error("git {command} failed: {stderr}")]
    Command {
        command: &'static str,
        stderr: String,
    },
}

/// One file of a commit's tree.
#[derive(Clone, Copy, Debug)]
pub struct TreeFile<'a> {
    pub path: &'a str,
    pub content: &'a [u8],
}

/// A bare repository under construction.
#[derive(Debug)]
pub struct RepositoryBuilder {
    git_dir: PathBuf,
    commits: u32,
}

impl RepositoryBuilder {
    /// Creates an empty bare repository at `git_dir`, or opens it again if it is already there.
    pub fn create(git_dir: &Path) -> Result<Self, FixtureError> {
        std::fs::create_dir_all(git_dir)?;
        let builder = Self {
            git_dir: git_dir.to_owned(),
            commits: 0,
        };
        builder.git(
            "init",
            &[
                "--quiet",
                "--bare",
                "--object-format=sha1",
                "--initial-branch=main",
            ],
            b"",
        )?;
        Ok(builder)
    }

    /// Commits a tree that holds exactly `files`, and returns the commit's SHA.
    pub fn commit(
        &mut self,
        message: &str,
        parent: Option<&str>,
        files: &[TreeFile<'_>],
    ) -> Result<String, FixtureError> {
        self.git("read-tree", &["--empty"], b"")?;
        let mut index = String::new();
        for file in files {
            let blob = self.git("hash-object", &["-w", "--stdin"], file.content)?;
            // Writing to a String cannot fail.
            write!(index, "100644 {blob}\t{}\0", file.path).ok();
        }
        self.git("update-index", &["-z", "--index-info"], index.as_bytes())?;
        let tree = self.git("write-tree", &[], b"")?;
        let mut arguments = vec![tree.as_str()];
        if let Some(parent) = parent {
            arguments.extend(["-p", parent]);
        }
        let commit = self.git("commit-tree", &arguments, message.as_bytes())?;
        self.commits += 1;
        Ok(commit)
    }

    /// Points `branch` at `commit`.
    pub fn set_branch(&self, branch: &str, commit: &str) -> Result<(), FixtureError> {
        self.git(
            "update-ref",
            &[&format!("refs/heads/{branch}"), commit],
            b"",
        )?;
        Ok(())
    }

    fn git(
        &self,
        command: &'static str,
        arguments: &[&str],
        stdin: &[u8],
    ) -> Result<String, FixtureError> {
        // One minute between commits, from 2026-01-01T00:00:00Z.
        let date = format!("{} +0000", 1_767_225_600 + self.commits * 60);
        let mut child = Command::new("git")
            .arg("--git-dir")
            .arg(&self.git_dir)
            .arg(command)
            .args(arguments)
            .env_clear()
            .envs(std::env::var_os("PATH").map(|path| ("PATH", path)))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "Docket Fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@docket.invalid")
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_NAME", "Docket Fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@docket.invalid")
            .env("GIT_COMMITTER_DATE", &date)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        // Every command here reads all its input before it writes much, so this can't deadlock.
        if let Some(mut pipe) = child.stdin.take()
            && let Err(error) = pipe.write_all(stdin)
            && error.kind() != io::ErrorKind::BrokenPipe
        {
            return Err(error.into());
        }
        let output = child.wait_with_output()?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout)
                .trim_end()
                .to_owned())
        } else {
            Err(FixtureError::Command {
                command,
                stderr: String::from_utf8_lossy(&output.stderr)
                    .trim_end()
                    .to_owned(),
            })
        }
    }
}
