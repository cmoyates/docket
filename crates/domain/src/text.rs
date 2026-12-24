//! Bounded text from untrusted sources, and how such text is made safe to show.

use std::borrow::Cow;
use std::fmt::{self, Write as _};

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

/// Text of 1 to `MAX` Unicode scalar values without control characters other than newline and
/// tab. A provider can't use it to flood the store or smuggle terminal escapes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BoundedText<const MAX: usize>(String);

/// A heading, such as a finding's title.
pub type Title = BoundedText<200>;
/// A paragraph or a few, such as a claim or a rationale.
pub type Prose = BoundedText<4000>;
/// A short machine-chosen name, such as a provider or a model.
pub type Name = BoundedText<100>;

/// Why text is not acceptable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidText {
    #[error("the text is blank")]
    Blank,
    #[error("the text is longer than {limit} characters")]
    TooLong { limit: usize },
    #[error("the text holds a control character")]
    ControlCharacter,
}

impl<const MAX: usize> BoundedText<MAX> {
    pub fn new(text: impl Into<String>) -> Result<Self, InvalidText> {
        let text = text.into();
        if text.trim().is_empty() {
            return Err(InvalidText::Blank);
        }
        if text.chars().count() > MAX {
            return Err(InvalidText::TooLong { limit: MAX });
        }
        if text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
        {
            return Err(InvalidText::ControlCharacter);
        }
        Ok(Self(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<const MAX: usize> TryFrom<String> for BoundedText<MAX> {
    type Error = InvalidText;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::new(text)
    }
}

impl<const MAX: usize> From<BoundedText<MAX>> for String {
    fn from(text: BoundedText<MAX>) -> Self {
        text.0
    }
}

impl<const MAX: usize> fmt::Display for BoundedText<MAX> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl<const MAX: usize> JsonSchema for BoundedText<MAX> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        format!("BoundedText{MAX}").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        // At least one non-blank character, and no control character but newline and tab.
        json_schema!({
            "type": "string",
            "minLength": 1,
            "maxLength": MAX,
            "pattern": r"^(?=[\s\S]*\S)[^\u0000-\u0008\u000b-\u001f\u007f-\u009f]*$",
        })
    }
}

/// Characters that reorder or hide text ("Trojan Source"), and control characters other than
/// newline and tab.
const fn is_deceptive(character: char) -> bool {
    matches!(
        character,
        '\u{0}'..='\u{8}'
            | '\u{b}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{ad}'
            | '\u{61c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

/// `text` with every invisible or reordering character spelled out, such as `⟨U+202E⟩`. Use it
/// for all repository and provider text on screen: what a reviewer reads is what is there.
pub fn reveal_hidden_characters(text: &str) -> Cow<'_, str> {
    if !text.chars().any(is_deceptive) {
        return Cow::Borrowed(text);
    }
    let mut shown = String::with_capacity(text.len() + 16);
    for character in text.chars() {
        if is_deceptive(character) {
            // Writing to a String cannot fail.
            write!(shown, "⟨U+{:04X}⟩", u32::from(character)).ok();
        } else {
            shown.push(character);
        }
    }
    Cow::Owned(shown)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{BoundedText, InvalidText, reveal_hidden_characters};

    #[test]
    fn enforces_the_limit_in_characters_not_bytes() {
        assert!(BoundedText::<3>::new("héé").is_ok());
        assert_eq!(
            BoundedText::<3>::new("abcd"),
            Err(InvalidText::TooLong { limit: 3 })
        );
    }

    #[test]
    fn refuses_blank_text_and_terminal_escapes() {
        assert_eq!(BoundedText::<9>::new(" \n"), Err(InvalidText::Blank));
        assert_eq!(
            BoundedText::<9>::new("\u{1b}[31m"),
            Err(InvalidText::ControlCharacter)
        );
        assert!(BoundedText::<9>::new("a\n\tb").is_ok());
    }

    #[test]
    fn reveals_bidirectional_overrides() {
        assert_eq!(
            reveal_hidden_characters("isAdmin\u{202e} }"),
            "isAdmin⟨U+202E⟩ }"
        );
        assert_eq!(reveal_hidden_characters("plain ünïcode"), "plain ünïcode");
    }

    proptest! {
        #[test]
        fn prop_revealed_text_hides_nothing_and_keeps_lines(text in any::<String>()) {
            let shown = reveal_hidden_characters(&text);
            prop_assert!(!shown.chars().any(super::is_deceptive));
            prop_assert_eq!(shown.matches('\n').count(), text.matches('\n').count());
        }
    }
}
