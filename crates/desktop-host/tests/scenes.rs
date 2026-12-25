//! The real program, headless: every scene draws, and a script can drive it.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

#[cfg(test)]
mod support {
    use super::*;

    pub(super) fn docket(folder: &Path, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_docket-desktop-host"))
            .args(["--theme", "light", "--data-folder"])
            .arg(folder.join("data"))
            .args(["--size", "1360x860", "--scale", "1"])
            .args(arguments)
            .current_dir(folder)
            .output()
            .expect("runs")
    }

    pub(super) fn tree(folder: &Path) -> Value {
        let text = std::fs::read(folder.join("tree.json")).expect("a tree was written");
        serde_json::from_slice(&text).expect("the tree is JSON")
    }

    /// Whether any element has this key.
    pub(super) fn has_key(tree: &Value, key: &str) -> bool {
        match tree {
            Value::Object(fields) => {
                fields.get("key").is_some_and(|value| value == key)
                    || fields.values().any(|value| has_key(value, key))
            }
            Value::Array(items) => items.iter().any(|item| has_key(item, key)),
            _ => false,
        }
    }
}

use support::{docket, has_key, tree};

#[test]
fn every_scene_draws_its_own_content() {
    for (scene, key) in [
        ("inbox", "inbox/list"),
        ("breakdown", "breakdown/item-0"),
        ("diff", "diff"),
        ("analyzing", "review/progress"),
        ("finding", "finding-card"),
        ("panel", "panel/accepted"),
        ("comment", "comment-preview"),
        ("palette", "palette/results"),
    ] {
        let folder = tempfile::tempdir().expect("temporary directory");
        let output = docket(
            folder.path(),
            &[
                "--scene",
                scene,
                "--snap",
                "scene.png",
                "--tree",
                "tree.json",
            ],
        );
        assert!(output.status.success(), "{scene}: {output:?}");
        let tree = tree(folder.path());
        assert!(has_key(&tree, key), "{scene} shows {key}");
        // Rune warns about content that sticks out of its parent.
        assert_eq!(tree["warnings"], Value::Array(Vec::new()), "{scene}");
        let image = std::fs::read(folder.path().join("scene.png")).expect("an image was written");
        assert!(image.starts_with(b"\x89PNG"), "{scene}");
    }
}

#[test]
fn a_script_reviews_the_demo() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/scripts/demo-review.json"
    );
    let output = docket(
        folder.path(),
        &["--script", script, "--tree", "tree.json", "--at", "7"],
    );
    assert!(output.status.success(), "{output:?}");
    let tree = tree(folder.path());
    assert!(has_key(&tree, "panel/accepted"));
    let text = tree.to_string();
    assert!(text.contains("cites code · accepted"));
    assert!(text.contains("cites code · needs investigation"));
}

/// Two processes, one after the other, that share nothing but the data folder.
#[test]
fn decisions_survive_a_restart_of_the_program() {
    const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/scripts/");
    let folder = tempfile::tempdir().expect("temporary directory");
    for (script, end) in [("demo-review.json", "7"), ("open-first-review.json", "1")] {
        let script = format!("{SCRIPTS}{script}");
        let output = docket(
            folder.path(),
            &["--script", &script, "--tree", "tree.json", "--at", end],
        );
        assert!(output.status.success(), "{output:?}");
    }
    let text = tree(folder.path()).to_string();
    assert!(text.contains("cites code · accepted"));
    assert!(text.contains("cites code · needs investigation"));
}

#[test]
fn the_log_names_events_but_nothing_private() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let output = docket(
        folder.path(),
        &["--scene", "comment", "--tree", "tree.json"],
    );
    assert!(output.status.success(), "{output:?}");
    let log = std::fs::read_to_string(folder.path().join("data/docket.log")).expect("a log");
    for event in [
        "review.open",
        "analysis.start",
        "analysis.complete",
        "comment.preview",
    ] {
        assert!(log.contains(event), "{event}");
    }
    for private in [
        "projects.ts",
        "updateProject",
        "project-atlas",
        "signed-in",
        "description",
    ] {
        assert!(!log.contains(private), "{private}");
    }
}

#[test]
fn a_wrong_option_is_explained() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let output = docket(folder.path(), &["--demmo"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown option --demmo"));
}

#[test]
fn diagnostics_say_what_happened_but_nothing_private() {
    let folder = tempfile::tempdir().expect("temporary directory");
    docket(
        folder.path(),
        &["--scene", "comment", "--tree", "tree.json"],
    );
    let output = docket(folder.path(), &["--diagnostics"]);
    assert!(output.status.success(), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(report["database"]["reviews"]["Ready for review"], 1);
    let log = report["log"].as_array().expect("the end of the log");
    assert!(log.iter().any(|line| line["event"] == "analysis.complete"));
    let text = report.to_string();
    let data = folder.path().to_string_lossy();
    for private in ["projects.ts", "updateProject", "project-atlas", &data] {
        assert!(!text.contains(private), "{private}");
    }
}
