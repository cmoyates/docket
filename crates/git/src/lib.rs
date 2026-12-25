//! Reads commits, changes and file versions from a local Git repository. It never writes, never
//! touches the network, and never runs a program that the repository names.

mod blobs;
mod command;
mod manifest;
mod patch;
mod repository;

pub use blobs::MAX_BLOB_BYTES;
pub use command::GitError;
pub use repository::{LoadedSnapshot, MAX_CHANGED_FILES, Repository};
