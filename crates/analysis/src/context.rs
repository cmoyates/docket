//! Chooses what a provider gets to see: the changed regions and nothing else, without anything
//! that looks like a secret.

use docket_domain::anchor::{LineRange, Side};
use docket_domain::orchestrator::{FileContext, HunkContext, Withheld};
use docket_domain::snapshot::{ChangedFile, HunkRange};
use docket_domain::source::SourceText;
use docket_git::LoadedSnapshot;

/// The most source text one request holds, in bytes.
pub const MAX_CONTEXT_BYTES: usize = 512 * 1024;

/// What replaces a line that looks like it holds a secret.
pub const REDACTED: &str = "[redacted by Docket: looks like a secret]";

/// What will be sent, and what was held back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderContext {
    pub files: Vec<FileContext>,
    pub redacted_lines: usize,
}

/// Selects the context for a change.
pub fn select(change: &LoadedSnapshot) -> ProviderContext {
    let mut budget = MAX_CONTEXT_BYTES;
    let mut redacted_lines = 0;
    let files = change
        .snapshot
        .files
        .iter()
        .map(|file| {
            let (hunks, withheld) = match reason_to_withhold(file) {
                Some(reason) => (Vec::new(), Some(reason)),
                None => match hunks(change, file, &mut budget) {
                    Some((hunks, redacted)) => {
                        redacted_lines += redacted;
                        (hunks, None)
                    }
                    None => (Vec::new(), Some(Withheld::OverLimit)),
                },
            };
            FileContext {
                old_path: file.old_path.clone(),
                new_path: file.new_path.clone(),
                status: file.status,
                hunks,
                withheld,
            }
        })
        .collect();
    ProviderContext {
        files,
        redacted_lines,
    }
}

fn reason_to_withhold(file: &ChangedFile) -> Option<Withheld> {
    if file.binary {
        return Some(Withheld::Binary);
    }
    if file.whitespace_only {
        return Some(Withheld::WhitespaceOnly);
    }
    [Side::Old, Side::New]
        .into_iter()
        .filter_map(|side| file.path(side))
        .any(|path| holds_credentials(path.file_name()))
        .then_some(Withheld::Credentials)
}

fn holds_credentials(file_name: &str) -> bool {
    let name = file_name.to_ascii_lowercase();
    let is_environment = name == ".env"
        || (name.starts_with(".env.") && !name.ends_with(".example") && !name.ends_with(".sample"));
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    is_environment
        || matches!(
            extension,
            "pem" | "key" | "p12" | "pfx" | "jks" | "keystore"
        )
        || matches!(
            name.as_str(),
            "id_rsa" | "id_ed25519" | "id_ecdsa" | ".netrc" | ".npmrc" | ".pypirc" | "credentials"
        )
}

/// The file's hunks and how many lines were replaced, or `None` if they don't fit the budget.
fn hunks(
    change: &LoadedSnapshot,
    file: &ChangedFile,
    budget: &mut usize,
) -> Option<(Vec<HunkContext>, usize)> {
    let mut redacted = 0;
    let mut remaining = *budget;
    let mut lines = |side, start: u32, count: u32| -> Option<Vec<String>> {
        let Some(source) = change.source(file, side) else {
            return Some(Vec::new());
        };
        let lines = safe_lines(source, start, count, &mut redacted);
        let size: usize = lines.iter().map(|line| line.len() + 1).sum();
        remaining = remaining.checked_sub(size)?;
        Some(lines)
    };
    let hunks = file
        .hunks
        .iter()
        .map(|range| {
            let HunkRange {
                old_start,
                old_count,
                new_start,
                new_count,
            } = *range;
            Some(HunkContext {
                range: *range,
                old_lines: lines(Side::Old, old_start, old_count)?,
                new_lines: lines(Side::New, new_start, new_count)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    *budget = remaining;
    Some((hunks, redacted))
}

fn safe_lines(source: &SourceText, start: u32, count: u32, redacted: &mut usize) -> Vec<String> {
    // A private key has no telling words after its first line, so everything up to the end goes.
    let mut in_private_key = false;
    (start..start.saturating_add(count))
        .filter_map(|line| source.excerpt(LineRange::new(line, line).ok()?))
        .map(|line| {
            let starts_key = line.contains("-----BEGIN") && line.contains("PRIVATE KEY");
            in_private_key |= starts_key;
            let hide = in_private_key || looks_secret(&line);
            if line.contains("-----END") {
                in_private_key = false;
            }
            if hide {
                *redacted += 1;
                REDACTED.to_owned()
            } else {
                line.into_owned()
            }
        })
        .collect()
}

/// Prefixes of well-known tokens, with the fewest characters that follow in a real one.
const TOKEN_PREFIXES: [(&str, usize); 12] = [
    ("ghp_", 30),
    ("gho_", 30),
    ("ghs_", 30),
    ("github_pat_", 30),
    ("glpat-", 16),
    ("sk-", 20),
    ("xoxb-", 16),
    ("xoxp-", 16),
    ("AKIA", 16),
    ("ASIA", 16),
    ("AIza", 30),
    ("eyJ", 40),
];

/// Names that a secret's value is usually assigned to.
const SECRET_NAMES: [&str; 8] = [
    "password",
    "passwd",
    "secret",
    "api_key",
    "apikey",
    "access_token",
    "auth_token",
    "private_key",
];

/// Whether a line probably holds a secret. It errs towards yes: a false alarm costs a provider
/// one line of context.
fn looks_secret(line: &str) -> bool {
    let is_token = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    let has_known_token = line.split(|c| !is_token(c)).any(|word| {
        TOKEN_PREFIXES.iter().any(|(prefix, rest)| {
            word.strip_prefix(prefix)
                .is_some_and(|value| value.len() >= *rest)
        })
    });
    has_known_token || assigns_secret(line)
}

/// Whether the line gives a quoted or bare literal of eight characters or more to a name like
/// `password`.
fn assigns_secret(line: &str) -> bool {
    let lower = line.to_ascii_lowercase().replace('-', "_");
    SECRET_NAMES.iter().any(|name| {
        lower.match_indices(name).any(|(position, _)| {
            let rest = &lower[position + name.len()..];
            let Some(separator) = rest.find(['=', ':']) else {
                return false;
            };
            // Something else in between means that the name isn't what is assigned to.
            if !rest[..separator]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '"' | '\'' | ' '))
            {
                return false;
            }
            let value = rest[separator + 1..].trim_start_matches(['=', ' ', '>']);
            let quoted = value.starts_with(['"', '\'', '`']);
            let value: String = value
                .trim_start_matches(['"', '\'', '`'])
                .chars()
                .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '`' | ';' | ','))
                .collect();
            let has_digit = value.chars().any(|c| c.is_ascii_digit());
            let is_expression = value.contains(['(', '{', '[', '<', '$']);
            value.len() >= 8 && !is_expression && (quoted || has_digit)
        })
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{holds_credentials, looks_secret};

    #[test]
    fn finds_tokens_and_assigned_secrets() {
        let token = format!("const t = \"{}{}\";", "ghp_", "a1B2".repeat(9));
        let key = format!("aws {}{}", "AKIA", "ABCDEFGH12345678");
        for line in [
            token.as_str(),
            key.as_str(),
            "password: 'correct-horse'",
            "DB_PASSWORD=hunter2hunter2",
            "\"api-key\": \"0123456789\"",
        ] {
            assert!(looks_secret(line), "{line}");
        }
    }

    #[test]
    fn leaves_ordinary_code_alone() {
        for line in [
            "requireSession(context.session, context.now);",
            "const password = readPassword(prompt);",
            "interface Login { password: string; secret?: string }",
            "// The secret is short: one line",
            "let api_key = env.get(\"KEY\");",
        ] {
            assert!(!looks_secret(line), "{line}");
        }
    }

    #[test]
    fn withholds_files_that_hold_credentials() {
        for name in [
            ".env",
            ".env.production",
            "server.pem",
            "id_ed25519",
            ".npmrc",
        ] {
            assert!(holds_credentials(name), "{name}");
        }
        for name in [".env.example", "keys.ts", "environment.ts"] {
            assert!(!holds_credentials(name), "{name}");
        }
    }

    proptest! {
        #[test]
        fn prop_any_line_can_be_checked(line in ".{0,200}") {
            looks_secret(&line);
        }
    }
}
