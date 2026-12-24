//! Analysis runs: one provider's pass over one snapshot.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::id::{ReviewId, RunId};
use crate::path::ObjectId;
use crate::text::{Name, Prose};
use crate::time::UnixMillis;

/// Who analysed the change, and with which instructions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderIdentity {
    pub name: Name,
    pub version: Name,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Name>,
    pub prompt_version: Name,
}

/// What a run consumed, when the provider says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Usage {
    pub input_tokens: u32,
    pub output_tokens: u32,
    /// Millionths of a US dollar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_micros: Option<u32>,
}

/// Why a run failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FailureCategory {
    /// The provider could not be reached, or stopped answering.
    Unavailable,
    Timeout,
    RateLimited,
    /// The provider refused the request.
    Rejected,
    /// The provider broke the protocol: a malformed, oversized or out-of-order message.
    Protocol,
    /// Docket closed while the run was in progress.
    Interrupted,
    Internal,
}

/// How far a run got.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "state")]
pub enum RunStatus {
    Running,
    Completed {
        usage: Option<Usage>,
    },
    Failed {
        category: FailureCategory,
        message: Prose,
        retryable: bool,
    },
    Cancelled,
}

/// One analysis of one snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisRun {
    pub id: RunId,
    pub review_id: ReviewId,
    pub base: ObjectId,
    pub head: ObjectId,
    /// Known once the provider introduces itself.
    pub provider: Option<ProviderIdentity>,
    pub status: RunStatus,
    pub started_at: UnixMillis,
    pub finished_at: Option<UnixMillis>,
}
