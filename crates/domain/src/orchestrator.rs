//! What Docket and the orchestrator process say to each other around the provider's events: a
//! greeting, one request, and a cancellation (ADR 0006).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::id::{ReviewId, RunId};
use crate::path::RepoPath;
use crate::protocol::{ProtocolVersion, SnapshotRef};
use crate::snapshot::{FileStatus, HunkRange};
use crate::text::Name;

/// The orchestrator's first line. Nothing is sent to it before this has been checked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Greeting {
    pub protocol_version: ProtocolVersion,
    pub provider: Name,
    /// Whether the provider sends what it is given to another machine.
    pub sends_code_elsewhere: bool,
}

/// What Docket tells the orchestrator.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum HostMessage {
    /// Analyse this change. A process gets one request.
    Analyze {
        review_id: ReviewId,
        run_id: RunId,
        snapshot: SnapshotRef,
        files: Vec<FileContext>,
    },
    /// Stop. So does the end of the input.
    Cancel,
}

/// The part of one changed file that a provider gets to see.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileContext {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_path: Option<RepoPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_path: Option<RepoPath>,
    pub status: FileStatus,
    pub hunks: Vec<HunkContext>,
    /// Why there are no hunks, if there would have been some.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withheld: Option<Withheld>,
}

/// Why a file's content is not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Withheld {
    Binary,
    /// Only whitespace changed, so there is nothing to analyse.
    WhitespaceOnly,
    /// The request had reached its size limit.
    OverLimit,
    /// The name says that it holds credentials.
    Credentials,
}

/// One hunk, with both sides' lines. Lines that look like secrets are replaced.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HunkContext {
    pub range: HunkRange,
    pub old_lines: Vec<String>,
    pub new_lines: Vec<String>,
}
