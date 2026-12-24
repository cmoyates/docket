//! Evidence: something a reviewer can check, with where it came from.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::anchor::CodeAnchor;
use crate::digest::ContentDigest;
use crate::id::{EvidenceId, RunId};
use crate::text::{Name, Prose};
use crate::time::UnixMillis;

/// What kind of thing the evidence is. A provider can claim only the first two; the others record
/// something Docket or a person did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EvidenceKind {
    /// Lines the change added, removed or shows as context.
    Diff,
    /// Lines of a changed file outside its hunks.
    Source,
    /// The result of a deterministic tool Docket ran itself.
    StaticAnalysis,
    /// The outcome of a test that really ran, with a receipt.
    Test,
    /// Something a person wrote.
    HumanNote,
}

/// Who or what produced a piece of evidence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", tag = "source", deny_unknown_fields)]
pub enum Provenance {
    /// Selected by a provider; Docket read the bytes itself.
    #[serde(rename_all = "camelCase")]
    Provider {
        run_id: RunId,
        provider: Name,
    },
    /// Produced by Docket's own deterministic analysis.
    Docket {
        tool: Name,
    },
    Human,
}

/// Proof that a command ran: what it was, how it ended, and a digest of its redacted output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ToolReceipt {
    pub command: Name,
    pub exit_code: i32,
    pub output_digest: ContentDigest,
}

/// Evidence Docket resolved against a snapshot. The digest covers the anchored lines as Docket
/// read them from Git, not as a provider quoted them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Evidence {
    pub id: EvidenceId,
    pub kind: EvidenceKind,
    pub anchor: CodeAnchor,
    pub content_digest: ContentDigest,
    /// Why the lines matter, in the producer's words. A claim, not a fact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Prose>,
    pub provenance: Provenance,
    pub recorded_at: UnixMillis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<ToolReceipt>,
}
