//! Content digests: how evidence proves which bytes it was taken from.

use std::fmt::{self, Write as _};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

/// A lowercase hexadecimal SHA-256 digest.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = r"^[0-9a-f]{64}$"))]
pub struct ContentDigest(String);

/// The text is not a lowercase hexadecimal SHA-256 digest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a content digest is 64 lowercase hexadecimal characters")]
pub struct InvalidDigest;

impl ContentDigest {
    pub fn of_bytes(bytes: &[u8]) -> Self {
        Self::from_hash(&Sha256::digest(bytes))
    }

    /// Digests a sequence of fields. Each is length-prefixed, so moving a character from one
    /// field to the next always changes the result.
    pub fn of_fields<'a>(fields: impl IntoIterator<Item = &'a str>) -> Self {
        let mut hasher = Sha256::new();
        for field in fields {
            hasher.update((field.len() as u64).to_be_bytes());
            hasher.update(field.as_bytes());
        }
        Self::from_hash(&hasher.finalize())
    }

    fn from_hash(hash: &[u8]) -> Self {
        let mut hex = String::with_capacity(hash.len() * 2);
        for byte in hash {
            // Writing to a String cannot fail.
            write!(hex, "{byte:02x}").ok();
        }
        Self(hex)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The first `length` characters, for display and derived identifiers.
    pub fn prefix(&self, length: usize) -> &str {
        self.0.get(..length).unwrap_or(&self.0)
    }
}

impl TryFrom<String> for ContentDigest {
    type Error = InvalidDigest;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let is_hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        if text.len() == 64 && text.bytes().all(is_hex) {
            Ok(Self(text))
        } else {
            Err(InvalidDigest)
        }
    }
}

impl From<ContentDigest> for String {
    fn from(digest: ContentDigest) -> Self {
        digest.0
    }
}

impl fmt::Display for ContentDigest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{ContentDigest, InvalidDigest};

    #[test]
    fn digests_known_bytes() {
        assert_eq!(
            ContentDigest::of_bytes(b"abc").as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn field_boundaries_change_the_digest() {
        assert_ne!(
            ContentDigest::of_fields(["ab", "c"]),
            ContentDigest::of_fields(["a", "bc"])
        );
    }

    #[test]
    fn rejects_text_that_is_not_a_digest() {
        assert_eq!(
            ContentDigest::try_from("ABC".to_owned()),
            Err(InvalidDigest)
        );
        assert_eq!(
            ContentDigest::try_from("A".repeat(64)),
            Err(InvalidDigest),
            "uppercase is not canonical"
        );
    }
}
