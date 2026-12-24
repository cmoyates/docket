//! Findings: claims about a change, never facts. Support comes from evidence, verdicts from people.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::anchor::{AnchorPrecision, CodeAnchor};
use crate::digest::ContentDigest;
use crate::evidence::Evidence;
use crate::id::{EvidenceId, FindingId, InvalidIdentifier, ReviewId, RunId};
use crate::text::{Prose, Title};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FindingCategory {
    Security,
    Behavior,
    Contract,
    ErrorHandling,
    Concurrency,
    DataMigration,
    Configuration,
    Tests,
    Maintainability,
}

impl FindingCategory {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Security => "security",
            Self::Behavior => "behavior",
            Self::Contract => "contract",
            Self::ErrorHandling => "error-handling",
            Self::Concurrency => "concurrency",
            Self::DataMigration => "data-migration",
            Self::Configuration => "configuration",
            Self::Tests => "tests",
            Self::Maintainability => "maintainability",
        }
    }
}

/// How bad it would be if the claim holds. Ordered from least to most severe.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }
}

/// The producer's estimate that the claim holds, as a whole percentage. It is not calibrated.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "u8", into = "u8")]
#[schemars(with = "u8", extend("maximum" = 100))]
pub struct ConfidencePercent(u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a confidence is between 0 and 100 percent")]
pub struct InvalidConfidence;

impl ConfidencePercent {
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for ConfidencePercent {
    type Error = InvalidConfidence;

    fn try_from(percent: u8) -> Result<Self, Self::Error> {
        if percent <= 100 {
            Ok(Self(percent))
        } else {
            Err(InvalidConfidence)
        }
    }
}

impl From<ConfidencePercent> for u8 {
    fn from(confidence: ConfidencePercent) -> Self {
        confidence.0
    }
}

/// How well evidence backs a finding. It says the cited code exists, not that the claim is true.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Support {
    /// At least one piece of evidence points at exactly the cited lines.
    Linked,
    /// Every cited place exists, but none matches what was quoted from it.
    Approximate,
    /// Nothing resolvable was cited: show it as a suggestion only.
    Unsupported,
}

impl Support {
    /// The support that `evidence` gives.
    pub fn from_evidence<'a>(evidence: impl IntoIterator<Item = &'a Evidence>) -> Self {
        let mut support = Self::Unsupported;
        for item in evidence {
            match item.anchor.precision {
                AnchorPrecision::Exact => return Self::Linked,
                AnchorPrecision::Approximate => support = Self::Approximate,
            }
        }
        support
    }
}

/// One run's version of a finding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Finding {
    pub id: FindingId,
    pub run_id: RunId,
    pub title: Title,
    pub category: FindingCategory,
    pub severity: Severity,
    pub confidence: ConfidencePercent,
    /// What the producer says is true of the code.
    pub claim: Prose,
    /// What should happen if the claim is right, so it can be tested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hypothesis: Option<Prose>,
    pub evidence_ids: Vec<EvidenceId>,
    pub support: Support,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_verification: Option<Prose>,
}

impl Finding {
    /// Identifies this wording. A decision remembers it, so Docket can say when a later run
    /// changed what the reviewer had judged.
    pub fn revision(&self) -> ContentDigest {
        ContentDigest::of_fields(
            [
                self.title.as_str(),
                self.category.as_str(),
                self.severity.as_str(),
                self.claim.as_str(),
            ]
            .into_iter()
            .chain(self.evidence_ids.iter().map(EvidenceId::as_str)),
        )
    }
}

/// What makes two runs' findings "the same finding": the review, the category, and the content of
/// the first cited lines. Rewording a title keeps the identity; changed code does not.
#[derive(Clone, Copy, Debug)]
pub struct FindingFingerprint<'a> {
    pub review_id: &'a ReviewId,
    pub category: FindingCategory,
    /// The first cited anchor and the digest of its lines, or `None` for an unsupported finding.
    pub primary: Option<(&'a CodeAnchor, &'a ContentDigest)>,
    pub title: &'a Title,
    /// Which finding this is among those of one run that share everything above, from 0.
    pub ordinal: usize,
}

impl FindingFingerprint<'_> {
    pub fn finding_id(&self) -> Result<FindingId, InvalidIdentifier> {
        let ordinal = self.ordinal.to_string();
        let mut fields = vec![self.review_id.as_str(), self.category.as_str(), &ordinal];
        match self.primary {
            Some((anchor, digest)) => fields.extend([
                "anchored",
                anchor.path.as_str(),
                anchor.side.as_str(),
                digest.as_str(),
            ]),
            None => fields.extend(["unanchored", self.title.as_str()]),
        }
        FindingId::new(format!(
            "finding_{}",
            ContentDigest::of_fields(fields).prefix(24)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{FindingCategory, FindingFingerprint};
    use crate::anchor::{AnchorPrecision, CodeAnchor, LineRange, Side};
    use crate::digest::ContentDigest;
    use crate::id::ReviewId;
    use crate::path::{ObjectId, RepoPath};
    use crate::text::Title;

    fn anchor(start: u32) -> CodeAnchor {
        CodeAnchor {
            path: RepoPath::new("src/a.ts").expect("valid"),
            side: Side::New,
            commit: ObjectId::new("a".repeat(40)).expect("valid"),
            blob: ObjectId::new("b".repeat(40)).expect("valid"),
            lines: LineRange::new(start, start + 1).expect("valid"),
            precision: AnchorPrecision::Exact,
        }
    }

    #[test]
    fn identity_survives_rewording_and_moved_lines_but_not_changed_code() {
        let review_id = ReviewId::new("review_1").expect("valid");
        let (code, other_code) = (
            ContentDigest::of_bytes(b"code"),
            ContentDigest::of_bytes(b"other"),
        );
        let id = |title: &str, anchor: &CodeAnchor, digest: &ContentDigest, ordinal| {
            FindingFingerprint {
                review_id: &review_id,
                category: FindingCategory::Security,
                primary: Some((anchor, digest)),
                title: &Title::new(title).expect("valid"),
                ordinal,
            }
            .finding_id()
            .expect("valid")
        };
        let original = id("Missing guard", &anchor(3), &code, 0);
        assert_eq!(original, id("Guard is missing", &anchor(3), &code, 0));
        assert_eq!(original, id("Missing guard", &anchor(9), &code, 0));
        assert_ne!(original, id("Missing guard", &anchor(3), &other_code, 0));
        assert_ne!(original, id("Missing guard", &anchor(3), &code, 1));
    }
}
