//! What is and isn't a change, in small files.

use docket_domain::path::RepoPath;
use docket_domain::source::SourceText;
use docket_semantic::{FileVersions, Language, compare, extract};
use proptest::prelude::*;

#[cfg(test)]
mod support {
    use super::*;

    /// The changes from `old` to `new` in one file, as `name: kind`.
    pub(super) fn changes(path: &str, old: &str, new: &str) -> Vec<String> {
        let path = RepoPath::new(path).expect("valid");
        let language = Language::of(&path).expect("known");
        let read = |text: &str| {
            let source = SourceText::new(text.as_bytes().to_vec());
            Some((path.clone(), extract(&source, language).expect("small")))
        };
        compare(&[FileVersions {
            old: read(old),
            new: read(new),
        }])
        .iter()
        .map(|change| {
            let name = &change.symbol().expect("one version").name;
            format!("{name}: {}", change.kind.as_str())
        })
        .collect()
    }
}

use support::changes;

#[test]
fn layout_and_comments_are_not_changes() {
    let old = "export function add(a: number, b: number) { return a + b; }";
    let new = "// Adds.\nexport function add(\n  a: number,\n  b: number,\n) {\n  /* sum */\n  return a + b\n}\n";
    assert_eq!(changes("a.ts", old, new), [""; 0]);
}

#[test]
fn signature_and_body_are_told_apart() {
    let old = "export const f = (a: number) => { return a; };\nclass Store { save(x: string) { return x; } }";
    let new = "export const f = (a: string) => { return a; };\nclass Store { save(x: string) { return x + 1; } }";
    assert_eq!(
        changes("a.ts", old, new),
        [
            // A class changes with its methods.
            "Store: body changed",
            "Store.save: body changed",
            "f: signature changed",
        ]
    );
}

#[test]
fn a_rename_is_not_a_removal() {
    let old = "fn first(x: u32) -> u32 { x + 1 }";
    let new = "fn second(x: u32) -> u32 { x + 1 }";
    assert_eq!(changes("a.rs", old, new), ["second: moved or renamed"]);
}

#[test]
fn tests_are_symbols_too() {
    let old = "test(\"works\", () => { check(1); });\nit.effect(\"runs\", () => run());";
    assert_eq!(
        changes("a.test.ts", old, "it.effect(\"runs\", () => run());"),
        ["works: removed"]
    );
    let old = "#[test]\nfn works() { check(1); }\n#[tokio::test]\nasync fn runs() { run(); }";
    let new = "#[tokio::test]\nasync fn runs() { run(); }";
    assert_eq!(changes("a.rs", old, new), ["works: removed"]);
}

#[test]
fn rust_methods_belong_to_their_type() {
    let old = "impl Store { pub fn save(&self) -> Result<(), E> { self.write()?; Ok(()) } }";
    let new =
        "impl Store { pub fn save(&self) -> Result<(), E> { self.write().unwrap(); Ok(()) } }";
    assert_eq!(changes("a.rs", old, new), ["Store.save: body changed"]);
}

#[test]
fn calls_are_found_by_their_last_name() {
    let source =
        SourceText::new(*b"function f() {\n  guard(x);\n  this.store.save(x);\n  new Error();\n}");
    let found = extract(&source, Language::TypeScript).expect("small");
    let calls: Vec<(&str, u32)> = found.symbols[0]
        .calls
        .iter()
        .map(|call| (call.name.as_str(), call.line))
        .collect();
    assert_eq!(calls, [("guard", 2), ("save", 3), ("Error", 4)]);
}

#[test]
fn broken_code_is_read_as_far_as_possible() {
    let source = SourceText::new(*b"function ok() {}\nfunction broken( {{{\n");
    let found = extract(&source, Language::TypeScript).expect("small");
    assert!(found.has_errors);
    assert!(found.symbols.iter().any(|symbol| symbol.name == "ok"));
}

#[test]
fn deep_nesting_does_not_exhaust_the_stack() {
    let source = SourceText::new("(".repeat(100_000).into_bytes());
    assert!(extract(&source, Language::Rust).is_some());
}

proptest! {
    #[test]
    fn prop_any_text_can_be_read(text in "([a-z(){}\\[\\]=>;\"'`/* \n]|fn |class |test\\(){0,80}") {
        for language in [Language::TypeScript, Language::Tsx, Language::Rust] {
            let source = SourceText::new(text.clone().into_bytes());
            let found = extract(&source, language).expect("small");
            for symbol in found.symbols {
                prop_assert!(source.line_bytes(symbol.lines).is_some(), "lines are in the file");
            }
        }
    }
}
