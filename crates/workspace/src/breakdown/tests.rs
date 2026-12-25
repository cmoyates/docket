use docket_domain::time::UnixMillis;
use docket_fixtures::{RepositoryBuilder, TreeFile, auth_regression};
use docket_git::{LoadedSnapshot, Repository};
use proptest::prelude::*;

use super::*;

type Files<'a> = &'a [(&'a str, &'a str)];

fn load(before: Files<'_>, after: Files<'_>) -> LoadedSnapshot {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut repository = RepositoryBuilder::create(folder.path()).expect("creates");
    let mut commit = |files: Files<'_>, parent: Option<&str>| {
        let tree: Vec<TreeFile<'_>> = files
            .iter()
            .map(|(path, text)| TreeFile {
                path,
                content: text.as_bytes(),
            })
            .collect();
        repository.commit("change", parent, &tree).expect("commits")
    };
    let base = commit(before, None);
    let head = commit(after, Some(&base));
    Repository::open(folder.path())
        .expect("opens")
        .snapshot(&base, &head, UnixMillis(0))
        .expect("snapshots")
}

fn breakdown(before: Files<'_>, after: Files<'_>) -> Breakdown {
    let change = load(before, after);
    Breakdown::new(&change.snapshot, &change.sources)
}

/// Each item as `section | name | what | effects | place`.
fn described(breakdown: &Breakdown) -> Vec<String> {
    breakdown
        .items
        .iter()
        .map(|item| {
            let target = item.target().expect("a place");
            let lines = target.lines.map_or_else(String::new, |lines| {
                format!(":{}-{}", lines.start(), lines.end())
            });
            let side = match target.side {
                Side::Old => " before",
                Side::New => "",
            };
            format!(
                "{} | {} | {} | {} | {}{lines}{side}",
                item.section.title(),
                item.name,
                item.what,
                item.effects.join("; "),
                target.path.as_str()
            )
        })
        .collect()
}

#[test]
fn the_demo_reads_as_a_list_of_what_changed() {
    let folder = tempfile::tempdir().expect("temporary directory");
    auth_regression::build(folder.path()).expect("builds");
    let change = Repository::open(folder.path())
        .expect("opens")
        .snapshot(
            auth_regression::BASE_BRANCH,
            auth_regression::HEAD_BRANCH,
            UnixMillis(0),
        )
        .expect("snapshots");
    let breakdown = Breakdown::new(&change.snapshot, &change.sources);
    insta::assert_snapshot!(described(&breakdown).join("\n"));
}

#[test]
fn a_private_declaration_is_not_an_interface() {
    let found = breakdown(
        &[(
            "a.ts",
            "function one(a: string) { return a; }\nexport function two(a: string) { return a; }\n",
        )],
        &[(
            "a.ts",
            "function one(a: number) { return a; }\nexport function two(a: number) { return a; }\n",
        )],
    );
    let sections: Vec<(&str, Section)> = found
        .items
        .iter()
        .map(|item| (item.name.as_str(), item.section))
        .collect();
    assert_eq!(
        sections,
        [
            ("two", Section::Interface),
            ("one", Section::Implementation)
        ]
    );
}

#[test]
fn a_call_that_is_gone_is_named_although_its_name_is_still_there() {
    let found = breakdown(
        &[("a.ts", "function save() {\n  check(1);\n}\n")],
        &[("a.ts", "function save() {\n  log(check);\n}\n")],
    );
    assert_eq!(
        found.items[0].effects,
        ["No longer calls check", "Now calls log"]
    );
}

#[test]
fn a_class_is_not_repeated_beside_its_members() {
    let before =
        "class Store {\n  save() {\n    return 1;\n  }\n  load() {\n    return 1;\n  }\n}\n";
    let edited = before.replacen("return 1", "return 2", 1);
    assert_eq!(
        described(&breakdown(&[("a.ts", before)], &[("a.ts", &edited)])),
        ["Implementation changed | Store.save | method · body changed |  | a.ts:2-4"]
    );
    // A field is no item of its own, so the class has to say it.
    let with_field = edited.replacen("{\n", "{\n  size = 0;\n", 1);
    assert_eq!(
        described(&breakdown(&[("a.ts", before)], &[("a.ts", &with_field)])),
        [
            "Implementation changed | Store | type · body changed |  | a.ts:1-9",
            "Implementation changed | Store.save | method · body changed |  | a.ts:3-5",
        ]
    );
    // A new class is one thing, not three.
    assert_eq!(
        described(&breakdown(
            &[("a.ts", "const a = 1;\n")],
            &[("a.ts", &format!("const a = 1;\n{before}"))]
        )),
        ["Added | Store | type · added |  | a.ts:2-9"]
    );
}

#[test]
fn what_no_symbol_explains_is_listed_too() {
    const OUTSIDE: &str = "imports, comments or other lines outside the items above";
    let before = "import { a } from \"./a.ts\";\n\nstart(a);\n\nfunction run() {\n  return 1;\n}\n";
    let other = |after: &str| described(&breakdown(&[("m.ts", before)], &[("m.ts", after)]));
    // Code at the top level.
    assert_eq!(
        other(&before.replace("start(a)", "start(null)")),
        [format!("Everything else | m.ts | {OUTSIDE} |  | m.ts:3-3")]
    );
    // It is not lost beside a symbol that changed.
    assert_eq!(
        other(
            &before
                .replace("start(a);\n", "")
                .replace("return 1", "return 2")
        ),
        [
            "Implementation changed | run | function · body changed |  | m.ts:4-6".to_owned(),
            format!("Everything else | m.ts | {OUTSIDE} |  | m.ts:3-3 before"),
        ]
    );
    // A comment inside a function whose code is the same.
    assert_eq!(
        other(&before.replace("  return 1", "  // One.\n  return 1")),
        [format!("Everything else | m.ts | {OUTSIDE} |  | m.ts:6-6")]
    );
}

/// The items of a change to one file, without the explanations.
fn listed(before: &str, after: &str) -> Vec<(Section, String, String)> {
    let found = breakdown(&[("a.ts", before)], &[("a.ts", after)]);
    let place = |item: &Item| {
        let lines = item.target().and_then(|target| target.lines);
        lines.map_or_else(String::new, |lines| {
            format!("{}-{}", lines.start(), lines.end())
        })
    };
    let items = found.items.iter();
    items
        .map(|item| (item.section, item.name.clone(), place(item)))
        .collect()
}

#[test]
fn a_move_that_changes_the_declaration_is_not_called_a_move() {
    let before = "export function open(path: string, safe = true) {\n  return go(path, safe);\n}\n";
    let renamed = before.replace("open", "load");
    let found = breakdown(&[("a.ts", before)], &[("a.ts", &renamed)]);
    assert_eq!(found.items[0].section, Section::Moved);
    assert_eq!(found.items[0].effects, ["Was called open"]);
    let weakened = renamed.replace("safe = true", "safe = false");
    let found = breakdown(&[("a.ts", before)], &[("a.ts", &weakened)]);
    assert_eq!(found.items[0].section, Section::Interface);
    assert_eq!(
        found.items[0].effects,
        ["Was called open", "Its declaration is different too"]
    );
}

#[test]
fn code_behind_a_comment_is_not_a_comment() {
    let before = "function run() {\n  return 1;\n}\n";
    let after = "/* Runs. */ evil();\nfunction run() {\n  return 2;\n}\n";
    assert_eq!(
        listed(before, after),
        [
            (Section::Implementation, "run".to_owned(), "2-4".to_owned()),
            (Section::Other, "a.ts".to_owned(), "1-1".to_owned()),
        ]
    );
    // A line that only looks like the middle of a comment.
    let after = "const x = 2\n* evil();\nfunction run() {\n  return 2;\n}\n";
    let run = listed(before, after)
        .into_iter()
        .find(|(_, name, _)| name == "run");
    assert_eq!(run.map(|(_, _, lines)| lines).as_deref(), Some("3-5"));
}

#[test]
fn every_place_that_no_symbol_explains_is_listed() {
    let middle = "function run() {\n  return 1;\n}\n".to_owned() + &"\n".repeat(12);
    let before = format!("start(1);\n{middle}stop(1);\n");
    let after = format!("start(2);\n{middle}stop(2);\n");
    assert_eq!(
        listed(&before, &after),
        [
            (Section::Other, "a.ts".to_owned(), "1-1".to_owned()),
            (Section::Other, "a.ts".to_owned(), "17-17".to_owned()),
        ]
    );
}

#[test]
fn code_on_the_line_of_a_symbol_is_not_part_of_it() {
    let before = "function run() {\n  return 1;\n}\n";
    for (after, line) in [
        ("function run() {\n  return 2;\n} evil();\n", "3-3"),
        ("evil(); function run() {\n  return 2;\n}\n", "1-1"),
    ] {
        let items = listed(before, after);
        let other = (Section::Other, "a.ts".to_owned(), line.to_owned());
        assert!(items.contains(&other), "{after}: {items:?}");
    }
    // What belongs to the declaration is no other code.
    let before = "export const one = () => 1;\n";
    let after = "export const one = () => 2; // Two.\n";
    assert_eq!(listed(before, after).len(), 1);
}

#[test]
fn files_that_cannot_be_broken_down_say_why() {
    let text = "one\ntwo\nthree\nfour\nfive\nsix\n";
    let found = breakdown(
        &[
            ("notes.md", text),
            ("old.md", text),
            ("logo.bin", "\0one"),
            ("broken.ts", "function a() {}\n"),
        ],
        &[
            ("notes.md", "one\n"),
            ("new.md", text),
            ("logo.bin", "\0two"),
            ("broken.ts", "function a( {{{ \n"),
        ],
    );
    let what = |name: &str| -> &str {
        let mut items = found.items.iter();
        items
            .find(|item| item.section == Section::Other && item.name == name)
            .map_or("missing", |item| &item.what)
    };
    assert_eq!(what("notes.md"), "not a language that Docket breaks down");
    assert_eq!(what("new.md"), "renamed from old.md");
    assert_eq!(what("logo.bin"), "binary file");
    assert!(what("broken.ts").starts_with("parts could not be parsed"));
}

#[test]
fn a_long_list_says_how_much_is_missing() {
    let functions: Vec<String> = (0..MAX_ITEMS + 5)
        .map(|number| format!("function f{number}() {{ return {number}; }}\n"))
        .collect();
    let found = breakdown(&[("a.ts", "\n")], &[("a.ts", &functions.concat())]);
    assert_eq!((found.items.len(), found.hidden), (MAX_ITEMS, 5));
}

#[test]
fn a_citation_belongs_to_the_smallest_item_it_touches() {
    let before = "class Store {\n  size = 0;\n  save() {\n    return 1;\n  }\n}\n";
    let after = "class Store {\n  size = 1;\n  save() {\n    return 2;\n  }\n}\n";
    let found = breakdown(&[("a.ts", before)], &[("a.ts", after)]);
    let path = RepoPath::new("a.ts").expect("valid");
    let name = |line| {
        let lines = LineRange::new(line, line).expect("valid");
        found
            .item_at(Side::New, &path, lines)
            .map(|position| found.items[position].name.as_str())
    };
    assert_eq!(name(2), Some("Store"));
    assert_eq!(name(4), Some("Store.save"));
    assert_eq!(name(40), None);
}

/// Pieces of a file: symbols, and lines that belong to none.
fn piece() -> impl Strategy<Value = String> {
    let word = prop_oneof![Just("a"), Just("b"), Just("c")];
    (0..9_u8, word.clone(), word).prop_map(|(kind, name, value)| match kind {
        0 => format!("import {{ {name} }} from \"{value}\";\n"),
        1 => format!("function {name}() {{\n  return {value};\n}}\n"),
        2 => format!("// {name} {value}\n"),
        3 => format!("{name}({value});\n"),
        4 => format!("class {name} {{\n  x = {value};\n  m() {{\n    {value}();\n  }}\n}}\n"),
        5 => format!("test(\"{name}\", () => {{\n  {value}();\n}});\n"),
        6 => format!("function {name}() {{ return {value}; }} {name}();\n"),
        7 => format!("/* {name} */ {name}({value});\n"),
        _ => "\n".to_owned(),
    })
}

proptest! {
    // Each case is a repository, which takes a while to build, so it holds many files.
    #![proptest_config(ProptestConfig {
        cases: ProptestConfig::default().cases.div_ceil(32),
        ..ProptestConfig::default()
    })]

    /// The breakdown stands in front of the diff, so it must not lose anything that changed.
    #[test]
    fn prop_every_changed_line_is_accounted_for(
        files in proptest::collection::vec(
            (
                proptest::collection::vec(piece(), 1..6),
                proptest::collection::vec(piece(), 1..6),
            ),
            20,
        ),
    ) {
        let files: Vec<(String, String, String)> = (0..)
            .zip(files)
            .map(|(number, (before, after))| {
                (format!("file{number}.ts"), before.concat(), after.concat())
            })
            .collect();
        let before: Vec<(&str, &str)> =
            files.iter().map(|(path, before, _)| (path.as_str(), before.as_str())).collect();
        let after: Vec<(&str, &str)> =
            files.iter().map(|(path, _, after)| (path.as_str(), after.as_str())).collect();
        let change = load(&before, &after);
        let found = Breakdown::new(&change.snapshot, &change.sources);
        prop_assert_eq!(found.hidden, 0);
        for (path, before, after) in &files {
            if before == after {
                continue;
            }
            let path = RepoPath::new(path.clone()).expect("valid");
            let listed = found.items.iter().any(|item| {
                [&item.old, &item.new].into_iter().flatten().any(|target| target.path == path)
            });
            prop_assert!(listed, "{path:?} is missing");
            // Items have to cover every new and every removed line.
            for (side, text, others) in [(Side::New, after, before), (Side::Old, before, after)] {
                for (number, line) in (1_u32..).zip(text.lines()) {
                    if line.trim().is_empty() || others.lines().any(|other| other == line) {
                        continue;
                    }
                    let lines = LineRange::new(number, number).expect("valid");
                    prop_assert!(
                        found.item_at(side, &path, lines).is_some(),
                        "{path:?} {side:?} {number}: {line}"
                    );
                }
            }
        }
    }
}
