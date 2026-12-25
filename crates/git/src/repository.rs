//! Opens a repository and takes snapshots of a change.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use docket_domain::anchor::Side;
use docket_domain::digest::ContentDigest;
use docket_domain::path::ObjectId;
use docket_domain::snapshot::{ChangedFile, FileStatus, RepositoryRef, ReviewSnapshot};
use docket_domain::source::SourceText;
use docket_domain::text::Name;
use docket_domain::time::UnixMillis;

use crate::command::{GitError, line, revisions, run, run_with_status};
use crate::patch::FilePatch;
use crate::{blobs, manifest, patch};

/// The most files a change may touch.
pub const MAX_CHANGED_FILES: usize = 3_000;

/// A local repository, opened for reading.
#[derive(Clone, Debug)]
pub struct Repository {
    git_dir: PathBuf,
    root: PathBuf,
    display_name: Name,
}

/// A snapshot with the text of both versions of every changed file, except files that are binary
/// or too large.
#[derive(Clone, Debug)]
pub struct LoadedSnapshot {
    pub snapshot: ReviewSnapshot,
    pub sources: BTreeMap<ObjectId, SourceText>,
}

impl LoadedSnapshot {
    /// The text of `file` on `side`, if it exists and was loaded.
    pub fn source(&self, file: &ChangedFile, side: Side) -> Option<&SourceText> {
        self.sources.get(file.blob(side)?)
    }
}

impl Repository {
    /// Opens the repository that holds `path`: a work tree, a folder inside one, or a bare one.
    pub fn open(path: &Path) -> Result<Self, GitError> {
        let folder = path.canonicalize().map_err(|_| GitError::NotARepository)?;
        // Ask from inside the folder; every later command names the repository outright.
        let mut command = std::process::Command::new("git");
        command.arg("-C").arg(&folder).args([
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
        ]);
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        let output = command.output().map_err(GitError::Unavailable)?;
        let git_dir = output
            .status
            .success()
            .then(|| line(&output.stdout))
            .flatten()
            .and_then(|text| PathBuf::from(text).canonicalize().ok())
            .ok_or(GitError::NotARepository)?;
        let root = if git_dir.file_name().is_some_and(|name| name == ".git") {
            git_dir.parent().map_or(folder, Path::to_path_buf)
        } else {
            git_dir.clone()
        };
        let folder_name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        let display_name = folder_name
            .and_then(|name| Name::new(name.trim_end_matches(".git")).ok())
            .or_else(|| Name::new("repository").ok())
            .ok_or(GitError::NotARepository)?;
        Ok(Self {
            git_dir,
            root,
            display_name,
        })
    }

    /// The repository's folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn reference(&self) -> RepositoryRef {
        RepositoryRef {
            identity: ContentDigest::of_bytes(self.root.as_os_str().as_encoded_bytes()),
            display_name: self.display_name.clone(),
        }
    }

    /// The commit that `revision` (a branch, tag, SHA or expression) names.
    pub fn resolve_commit(&self, revision: &str) -> Result<ObjectId, GitError> {
        let (output, success) = run_with_status(&self.git_dir, "rev-parse", |command| {
            command.args(["--verify", "--quiet"]);
            revisions(command, [format!("{revision}^{{commit}}")]);
        })?;
        if !success {
            return Err(GitError::UnknownRevision);
        }
        line(&output)
            .and_then(|text| ObjectId::new(text).ok())
            .ok_or(GitError::UnknownRevision)
    }

    /// The best common ancestor of two commits.
    pub fn merge_base(&self, one: &ObjectId, other: &ObjectId) -> Result<ObjectId, GitError> {
        let (output, success) = run_with_status(&self.git_dir, "merge-base", |command| {
            revisions(command, [one.as_str(), other.as_str()]);
        })?;
        if !success {
            return Err(GitError::NoCommonAncestor);
        }
        line(&output)
            .and_then(|text| ObjectId::new(text).ok())
            .ok_or(GitError::UnexpectedOutput {
                command: "merge-base",
            })
    }

    /// Whether `ancestor` can be reached from `commit`.
    pub fn is_ancestor(&self, ancestor: &ObjectId, commit: &ObjectId) -> Result<bool, GitError> {
        match self.merge_base(ancestor, commit) {
            Ok(base) => Ok(base == *ancestor),
            Err(GitError::NoCommonAncestor) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Reads what `head` changes since it left `target`, as a pull request shows it.
    pub fn snapshot(
        &self,
        target: &str,
        head: &str,
        now: UnixMillis,
    ) -> Result<LoadedSnapshot, GitError> {
        let head = self.resolve_commit(head)?;
        let base = self.merge_base(&self.resolve_commit(target)?, &head)?;
        self.snapshot_between(base, head, now)
    }

    /// Reads the difference between exactly these two commits, such as those of a stored review.
    pub fn snapshot_between(
        &self,
        base: ObjectId,
        head: ObjectId,
        now: UnixMillis,
    ) -> Result<LoadedSnapshot, GitError> {
        let changes = manifest::parse(&self.diff_tree(&base, &head, &["--raw", "-z"])?)?;
        if changes.len() > MAX_CHANGED_FILES {
            return Err(GitError::TooManyFiles {
                count: changes.len(),
                limit: MAX_CHANGED_FILES,
            });
        }
        let patch = self.diff_tree(
            &base,
            &head,
            &[
                "--patch",
                "--unified=3",
                "--diff-algorithm=myers",
                "--full-index",
            ],
        )?;
        let mut patches = patch::parse(&patch)?.into_iter();
        let sources = blobs::read(
            &self.git_dir,
            changes
                .iter()
                .flat_map(|change| [&change.old_blob, &change.new_blob])
                .flatten(),
        )?;
        let mut files = Vec::with_capacity(changes.len());
        for change in changes {
            let mut next = || {
                patches.next().ok_or(GitError::UnexpectedOutput {
                    command: "diff-tree --patch",
                })
            };
            let mut patch = next()?;
            if change.status == FileStatus::TypeChanged {
                // Git writes a type change as a deletion followed by an addition.
                let added = next()?;
                patch.additions += added.additions;
                patch.binary |= added.binary;
                patch.hunks.extend(added.hunks);
            }
            if change.is_submodule {
                patch = FilePatch::default();
            }
            let text = |blob: &Option<ObjectId>| blob.as_ref().and_then(|id| sources.get(id));
            let whitespace_only = !patch.hunks.is_empty()
                && match (text(&change.old_blob), text(&change.new_blob)) {
                    (Some(old), Some(new)) => without_whitespace(old).eq(without_whitespace(new)),
                    _ => false,
                };
            files.push(ChangedFile {
                old_path: change.old_path,
                new_path: change.new_path,
                status: change.status,
                binary: patch.binary,
                whitespace_only,
                old_blob: change.old_blob,
                new_blob: change.new_blob,
                additions: patch.additions,
                deletions: patch.deletions,
                hunks: patch.hunks,
            });
        }
        if patches.next().is_some() {
            return Err(GitError::UnexpectedOutput {
                command: "diff-tree --patch",
            });
        }
        // Binary content is of no use as text.
        let mut sources = sources;
        for file in files.iter().filter(|file| file.binary) {
            for side in [Side::Old, Side::New] {
                if let Some(blob) = file.blob(side) {
                    sources.remove(blob);
                }
            }
        }
        Ok(LoadedSnapshot {
            snapshot: ReviewSnapshot {
                repository: self.reference(),
                base,
                head,
                files,
                created_at: now,
            },
            sources,
        })
    }

    fn diff_tree(
        &self,
        base: &ObjectId,
        head: &ObjectId,
        format: &[&str],
    ) -> Result<Vec<u8>, GitError> {
        let empty_tree = run(&self.git_dir, "hash-object", |command| {
            command.args(["-t", "tree", "/dev/null"]);
        })?;
        let empty_tree = line(&empty_tree).unwrap_or_default().to_owned();
        run(&self.git_dir, "diff-tree", |command| {
            command
                // Otherwise the change's own .gitattributes could declare its files binary and so
                // hide what it does to them.
                .env("GIT_ATTR_SOURCE", empty_tree)
                .args(["-r", "--no-ext-diff", "--no-textconv", "--no-color"])
                .args(["--no-abbrev", "--find-renames=50%", "-l1000"])
                .args(format);
            revisions(command, [base.as_str(), head.as_str()]);
        })
    }
}

fn without_whitespace(source: &SourceText) -> impl Iterator<Item = u8> + '_ {
    source
        .bytes()
        .iter()
        .copied()
        .filter(|byte| !byte.is_ascii_whitespace())
}
