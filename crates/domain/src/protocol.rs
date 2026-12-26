//! What an analysis provider may tell Docket, and nothing else.
//!
//! Everything here is untrusted. A provider *proposes*: it names lines, and Docket reads them
//! itself; it names a finding, and Docket decides its identity and support. Decoding is strict:
//! unknown kinds, unknown fields and oversized messages are errors, not guesses.

use schemars::{JsonSchema, Schema};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::anchor::{LineRange, Side};
use crate::finding::{ConfidencePercent, FindingCategory, Severity};
use crate::id::{EventId, ProviderRef, ReviewId, RunId};
use crate::path::{ObjectId, RepoPath};
use crate::run::{FailureCategory, ProviderIdentity, Usage};
use crate::text::{Prose, Title};

/// The protocol this build speaks. A peer must have the same major version, and a minor version
/// no newer than this one.
pub const PROTOCOL_VERSION: ProtocolVersion = ProtocolVersion { major: 1, minor: 1 };

/// The largest message, in bytes. It bounds what one line of provider output can allocate.
pub const MAX_MESSAGE_BYTES: usize = 256 * 1024;
/// The most evidence one finding may cite.
pub const MAX_EVIDENCE_PER_FINDING: usize = 32;
/// The most events one run may send.
pub const MAX_EVENTS_PER_RUN: u32 = 2_000;

/// A protocol version, written `major.minor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = r"^(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})$"))]
pub struct ProtocolVersion {
    pub major: u16,
    pub minor: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a protocol version is written major.minor")]
pub struct InvalidProtocolVersion;

impl ProtocolVersion {
    /// Whether a build that speaks `self` can read a peer that speaks `peer`.
    pub const fn accepts(self, peer: Self) -> bool {
        self.major == peer.major && peer.minor <= self.minor
    }
}

impl TryFrom<String> for ProtocolVersion {
    type Error = InvalidProtocolVersion;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let number = |part: &str| {
            let canonical = part == "0" || !part.starts_with('0');
            let digits = part.bytes().all(|byte| byte.is_ascii_digit());
            (canonical && digits)
                .then(|| part.parse::<u16>().ok())
                .flatten()
                .ok_or(InvalidProtocolVersion)
        };
        let (major, minor) = text.split_once('.').ok_or(InvalidProtocolVersion)?;
        Ok(Self {
            major: number(major)?,
            minor: number(minor)?,
        })
    }
}

impl From<ProtocolVersion> for String {
    fn from(version: ProtocolVersion) -> Self {
        format!("{}.{}", version.major, version.minor)
    }
}

/// The commits an event is about. Docket drops a run whose commits aren't the ones it asked for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnapshotRef {
    pub base_sha: ObjectId,
    pub head_sha: ObjectId,
}

/// One message from a provider.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = close_envelope)]
pub struct ProviderEvent {
    pub protocol_version: ProtocolVersion,
    pub event_id: EventId,
    pub review_id: ReviewId,
    pub run_id: RunId,
    /// Counts from 0 without gaps.
    pub sequence: u32,
    pub snapshot: SnapshotRef,
    #[serde(flatten)]
    pub body: EventBody,
}

/// Rewrites the derived schema, an open object plus one open object for each kind, as one closed
/// object for each kind. That is what [`ProviderEvent::decode`] accepts.
fn close_envelope(schema: &mut Schema) {
    let Some(envelope) = schema.as_object_mut() else {
        return;
    };
    let take = |envelope: &mut Map<String, Value>, key| envelope.remove(key);
    let properties = take(envelope, "properties");
    let required = take(envelope, "required");
    take(envelope, "type");
    let Some(Value::Array(kinds)) = envelope.get_mut("oneOf") else {
        return;
    };
    for kind in kinds.iter_mut().filter_map(Value::as_object_mut) {
        if let (Some(Value::Object(shared)), Some(Value::Object(own))) =
            (&properties, kind.get_mut("properties"))
        {
            own.extend(shared.clone());
        }
        if let (Some(Value::Array(shared)), Some(Value::Array(own))) =
            (&required, kind.get_mut("required"))
        {
            own.extend(shared.iter().cloned());
        }
        kind.insert("additionalProperties".to_owned(), Value::Bool(false));
    }
}

/// What a provider can say.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", content = "payload")]
pub enum EventBody {
    /// Always first.
    #[serde(rename = "run.started")]
    RunStarted(ProviderIdentity),
    #[serde(rename = "run.progress")]
    RunProgress(Progress),
    #[serde(rename = "evidence.proposed")]
    EvidenceProposed(EvidenceProposal),
    #[serde(rename = "finding.proposed")]
    FindingProposed(FindingProposal),
    #[serde(rename = "surface.proposed")]
    SurfaceProposed(SurfaceProposal),
    /// One of the last three is always the last event.
    #[serde(rename = "run.completed")]
    RunCompleted(Completion),
    #[serde(rename = "run.failed")]
    RunFailed(Failure),
    #[serde(rename = "run.cancelled")]
    RunCancelled(Cancellation),
}

impl EventBody {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::RunStarted(_) => "run.started",
            Self::RunProgress(_) => "run.progress",
            Self::EvidenceProposed(_) => "evidence.proposed",
            Self::FindingProposed(_) => "finding.proposed",
            Self::SurfaceProposed(_) => "surface.proposed",
            Self::RunCompleted(_) => "run.completed",
            Self::RunFailed(_) => "run.failed",
            Self::RunCancelled(_) => "run.cancelled",
        }
    }

    /// Whether the run is over after this event.
    pub const fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::RunCompleted(_) | Self::RunFailed(_) | Self::RunCancelled(_)
        )
    }
}

/// What a run is doing, for the progress line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    ReadingDiff,
    CollectingEvidence,
    Reviewing,
    ComposingSurface,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Progress {
    pub stage: Stage,
    pub completed: u32,
    pub total: u32,
}

/// Lines a provider wants to cite. It can't claim a test result or a tool run: there is no way to
/// say so.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvidenceProposal {
    pub evidence_ref: ProviderRef,
    pub path: RepoPath,
    pub side: Side,
    pub lines: LineRange,
    /// What the provider believes the lines say. Docket compares it with the real text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<Prose>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Prose>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindingProposal {
    pub finding_ref: ProviderRef,
    pub title: Title,
    pub category: FindingCategory,
    pub severity: Severity,
    pub confidence: ConfidencePercent,
    pub claim: Prose,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hypothesis: Option<Prose>,
    /// Evidence proposed earlier in the run, the most important first.
    #[schemars(length(max = 32))]
    pub evidence_refs: Vec<ProviderRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_verification: Option<Prose>,
}

/// A generated panel. The document is opaque here; the surface catalog validates it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SurfaceProposal {
    pub surface_ref: ProviderRef,
    pub document: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Completion {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
    /// What of the change was not analysed, in words. Without it, everything was that was sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gaps: Option<Prose>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Failure {
    pub category: FailureCategory,
    pub message: Prose,
    pub retryable: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cancellation {}

/// Why a message was refused. The text never repeats the message, which may hold private code.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    #[error("the message is {actual} bytes; the limit is {MAX_MESSAGE_BYTES}")]
    TooLarge { actual: usize },
    #[error("the message is not a JSON envelope (line {line}, column {column})")]
    MalformedEnvelope { line: usize, column: usize },
    #[error("the message speaks protocol {major}.{minor}, which this build can't read")]
    UnsupportedVersion { major: u16, minor: u16 },
    #[error("the message kind is unknown")]
    UnknownKind,
    #[error("the payload of {kind} is invalid")]
    InvalidPayload { kind: &'static str },
}

/// The version alone, read first so a newer peer gets a version error and not a field error.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionProbe {
    protocol_version: ProtocolVersion,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawEvent {
    protocol_version: ProtocolVersion,
    event_id: EventId,
    review_id: ReviewId,
    run_id: RunId,
    sequence: u32,
    snapshot: SnapshotRef,
    kind: String,
    payload: Value,
}

fn payload<T: DeserializeOwned>(kind: &'static str, value: Value) -> Result<T, DecodeError> {
    serde_json::from_value(value).map_err(|_| DecodeError::InvalidPayload { kind })
}

impl ProviderEvent {
    /// Decodes one message, checking size, version, kind and payload in that order.
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.len() > MAX_MESSAGE_BYTES {
            return Err(DecodeError::TooLarge {
                actual: bytes.len(),
            });
        }
        let malformed = |error: serde_json::Error| DecodeError::MalformedEnvelope {
            line: error.line(),
            column: error.column(),
        };
        let VersionProbe {
            protocol_version: ProtocolVersion { major, minor },
        } = serde_json::from_slice(bytes).map_err(malformed)?;
        if !PROTOCOL_VERSION.accepts(ProtocolVersion { major, minor }) {
            return Err(DecodeError::UnsupportedVersion { major, minor });
        }
        let raw: RawEvent = serde_json::from_slice(bytes).map_err(malformed)?;
        let body = match raw.kind.as_str() {
            "run.started" => EventBody::RunStarted(payload("run.started", raw.payload)?),
            "run.progress" => EventBody::RunProgress(payload("run.progress", raw.payload)?),
            "evidence.proposed" => {
                EventBody::EvidenceProposed(payload("evidence.proposed", raw.payload)?)
            }
            "finding.proposed" => {
                let finding: FindingProposal = payload("finding.proposed", raw.payload)?;
                if finding.evidence_refs.len() > MAX_EVIDENCE_PER_FINDING {
                    return Err(DecodeError::InvalidPayload {
                        kind: "finding.proposed",
                    });
                }
                EventBody::FindingProposed(finding)
            }
            "surface.proposed" => {
                EventBody::SurfaceProposed(payload("surface.proposed", raw.payload)?)
            }
            "run.completed" => EventBody::RunCompleted(payload("run.completed", raw.payload)?),
            "run.failed" => EventBody::RunFailed(payload("run.failed", raw.payload)?),
            "run.cancelled" => EventBody::RunCancelled(payload("run.cancelled", raw.payload)?),
            _ => return Err(DecodeError::UnknownKind),
        };
        Ok(Self {
            protocol_version: raw.protocol_version,
            event_id: raw.event_id,
            review_id: raw.review_id,
            run_id: raw.run_id,
            sequence: raw.sequence,
            snapshot: raw.snapshot,
            body,
        })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::{Value, json};

    use super::{DecodeError, EventBody, MAX_MESSAGE_BYTES, ProviderEvent};

    fn envelope(kind: &str, payload: &Value) -> Value {
        json!({
            "protocolVersion": "1.0",
            "eventId": "evt_1",
            "reviewId": "review_1",
            "runId": "run_1",
            "sequence": 0,
            "snapshot": { "baseSha": "a".repeat(40), "headSha": "b".repeat(40) },
            "kind": kind,
            "payload": payload,
        })
    }

    fn decode(value: &Value) -> Result<ProviderEvent, DecodeError> {
        ProviderEvent::decode(value.to_string().as_bytes())
    }

    fn finding() -> Value {
        json!({
            "findingRef": "f1",
            "title": "Missing guard",
            "category": "security",
            "severity": "high",
            "confidence": 77,
            "claim": "Any signed-in user can update any project.",
            "evidenceRefs": ["e1"],
        })
    }

    #[test]
    fn round_trips_a_finding() {
        let event = decode(&envelope("finding.proposed", &finding())).expect("valid");
        assert!(matches!(event.body, EventBody::FindingProposed(_)));
        let encoded = serde_json::to_vec(&event).expect("serializes");
        assert_eq!(ProviderEvent::decode(&encoded), Ok(event));
    }

    #[test]
    fn a_newer_version_is_reported_as_such_even_with_unknown_fields() {
        for version in ["1.2", "2.0"] {
            let mut message = envelope("finding.proposed", &finding());
            message["protocolVersion"] = json!(version);
            message["newField"] = json!(true);
            assert!(matches!(
                decode(&message),
                Err(DecodeError::UnsupportedVersion { .. })
            ));
        }
    }

    #[test]
    fn unknown_kinds_fields_and_enum_values_are_errors() {
        assert_eq!(
            decode(&envelope("shell.execute", &json!({}))),
            Err(DecodeError::UnknownKind)
        );
        let invalid = Err(DecodeError::InvalidPayload {
            kind: "finding.proposed",
        });
        let mut extra = finding();
        extra["verified"] = json!(true);
        assert_eq!(decode(&envelope("finding.proposed", &extra)), invalid);
        let mut severity = finding();
        severity["severity"] = json!("catastrophic");
        assert_eq!(decode(&envelope("finding.proposed", &severity)), invalid);
        let mut confidence = finding();
        confidence["confidence"] = json!(101);
        assert_eq!(decode(&envelope("finding.proposed", &confidence)), invalid);
    }

    #[test]
    fn a_provider_cannot_present_a_test_result_as_evidence() {
        let proposal = json!({
            "evidenceRef": "e1", "path": "src/a.ts", "side": "new",
            "lines": { "startLine": 1, "endLine": 1 }, "kind": "test",
        });
        assert_eq!(
            decode(&envelope("evidence.proposed", &proposal)),
            Err(DecodeError::InvalidPayload {
                kind: "evidence.proposed"
            })
        );
    }

    #[test]
    fn oversized_messages_are_refused_before_parsing() {
        let bytes = vec![b'{'; MAX_MESSAGE_BYTES + 1];
        assert_eq!(
            ProviderEvent::decode(&bytes),
            Err(DecodeError::TooLarge {
                actual: MAX_MESSAGE_BYTES + 1
            })
        );
    }

    #[test]
    fn errors_do_not_repeat_message_content() {
        let mut secret = finding();
        secret["title"] = json!({ "token": "do-not-leak" });
        let error = decode(&envelope("finding.proposed", &secret)).expect_err("invalid");
        assert!(!format!("{error} {error:?}").contains("do-not-leak"));
    }

    proptest! {
        #[test]
        fn prop_arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..512)) {
            prop_assert!(ProviderEvent::decode(&bytes).is_err());
        }
    }
}
