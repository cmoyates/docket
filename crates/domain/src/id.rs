//! Typed identifiers. Each is a distinct type, so a run can't be passed where a finding belongs.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::digest::ContentDigest;

/// The longest identifier Docket accepts, in bytes.
pub const MAX_IDENTIFIER_LENGTH: usize = 128;

/// Why text is not an identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidIdentifier {
    #[error("an identifier can't be empty")]
    Empty,
    #[error("an identifier is at most {MAX_IDENTIFIER_LENGTH} characters")]
    TooLong,
    #[error("an identifier holds only ASCII letters, digits, '_', '-', '.' and ':'")]
    ForbiddenCharacter,
}

fn validate(text: &str) -> Result<(), InvalidIdentifier> {
    if text.is_empty() {
        return Err(InvalidIdentifier::Empty);
    }
    if text.len() > MAX_IDENTIFIER_LENGTH {
        return Err(InvalidIdentifier::TooLong);
    }
    let allowed =
        |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':');
    if text.bytes().all(allowed) {
        Ok(())
    } else {
        Err(InvalidIdentifier::ForbiddenCharacter)
    }
}

macro_rules! identifiers {
    ($($(#[$meta:meta])* $name:ident;)+) => {$(
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
        #[serde(try_from = "String", into = "String")]
        #[schemars(with = "String", extend("minLength" = 1, "maxLength" = 128, "pattern" = r"^[A-Za-z0-9_.:-]+$"))]
        pub struct $name(String);

        impl $name {
            pub fn new(text: impl Into<String>) -> Result<Self, InvalidIdentifier> {
                let text = text.into();
                validate(&text)?;
                Ok(Self(text))
            }

            /// `prefix_` and the start of a digest: the same content gets the same identifier.
            /// `prefix` is a short constant that is itself a valid identifier.
            pub fn from_digest(prefix: &'static str, digest: &ContentDigest) -> Self {
                Self(format!("{prefix}_{}", digest.prefix(24)))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = InvalidIdentifier;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                Self::new(text)
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    )+};
}

identifiers! {
    /// One review of one change in one repository, across every push to it.
    ReviewId;
    /// One analysis of one snapshot.
    RunId;
    /// Evidence that Docket has resolved against a snapshot.
    EvidenceId;
    /// A finding, stable across analysis runs (see [`crate::finding::FindingFingerprint`]).
    FindingId;
    /// A generated review surface.
    SurfaceId;
    /// One entry of the append-only decision log.
    DecisionId;
    /// One protocol event. A repeated identifier is a duplicate delivery.
    EventId;
    /// A name a provider gives something within one run. Never trusted as a stable identity.
    ProviderRef;
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{InvalidIdentifier, MAX_IDENTIFIER_LENGTH, ReviewId};

    #[test]
    fn rejects_empty_long_and_unsafe_text() {
        assert_eq!(ReviewId::new(""), Err(InvalidIdentifier::Empty));
        assert_eq!(
            ReviewId::new("a".repeat(MAX_IDENTIFIER_LENGTH + 1)),
            Err(InvalidIdentifier::TooLong)
        );
        assert_eq!(
            ReviewId::new("../escape"),
            Err(InvalidIdentifier::ForbiddenCharacter)
        );
    }

    proptest! {
        #[test]
        fn prop_valid_identifiers_round_trip_through_json(text in "[A-Za-z0-9_.:-]{1,128}") {
            let id = ReviewId::new(text).expect("matches the grammar");
            let json = serde_json::to_string(&id).expect("serializes");
            prop_assert_eq!(serde_json::from_str::<ReviewId>(&json).expect("parses"), id);
        }

        #[test]
        fn prop_decoding_and_construction_agree(text in ".{0,140}") {
            let json = serde_json::to_string(&text).expect("serializes");
            prop_assert_eq!(
                serde_json::from_str::<ReviewId>(&json).is_ok(),
                ReviewId::new(text).is_ok()
            );
        }
    }
}
