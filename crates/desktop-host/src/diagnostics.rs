//! A report for a bug: what is installed, what state the data is in, and the end of the log. It
//! is printed for the reviewer to read, and Docket sends it nowhere.

use std::collections::BTreeMap;
use std::path::Path;

use docket_analysis::{LocalProvider, MockBehavior, MockProvider};
use docket_domain::time::UnixMillis;
use docket_workspace::{Model, Screen};
use serde_json::{Map, Value, json};

use crate::banner;

/// How many of the log's last lines are included.
const LOG_LINES: usize = 200;

/// The only fields of a log line that are included. The log should hold nothing private to
/// begin with; this keeps out a field that a later change adds carelessly.
const LOG_FIELDS: [&str; 16] = [
    "event",
    "review_id",
    "run_id",
    "subject",
    "reference",
    "error",
    "violation",
    "reason",
    "kind",
    "duration_ms",
    "files",
    "redacted_lines",
    "evidence",
    "findings",
    "panels",
    "build",
];

/// Reads the data folder and describes it.
pub fn diagnostics(folder: &Path) -> Value {
    json!({
        "build": banner(),
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "database": database(folder),
        "log": log(folder),
    })
}

fn database(folder: &Path) -> Value {
    // Opening would create a folder that isn't there.
    if !folder.join("reviews.sqlite").exists() {
        return json!({ "state": "none yet" });
    }
    let provider = Box::new(LocalProvider {
        demo: MockProvider::new(MockBehavior::Normal, 0),
    });
    match Model::open(folder, provider, UnixMillis(0)).map(|model| model.screen()) {
        Ok(Screen::Inbox(inbox)) => {
            let mut statuses: BTreeMap<&str, usize> = BTreeMap::new();
            for review in &inbox.reviews {
                *statuses.entry(review.status).or_default() += 1;
            }
            json!({ "state": "readable", "reviews": statuses, "damaged": inbox.damaged })
        }
        Ok(Screen::Review(_)) => json!({ "state": "readable" }),
        Err(error) => json!({ "state": error.to_string() }),
    }
}

fn log(folder: &Path) -> Vec<Value> {
    let text = std::fs::read_to_string(folder.join("docket.log")).unwrap_or_default();
    let mut lines: Vec<Value> = text
        .lines()
        .rev()
        .take(LOG_LINES)
        .filter_map(|line| serde_json::from_str(line).ok())
        .map(|line: Value| {
            let mut kept: Map<String, Value> = ["timestamp", "level"]
                .into_iter()
                .filter_map(|name| Some((name.to_owned(), line.get(name)?.clone())))
                .collect();
            kept.extend(
                LOG_FIELDS
                    .into_iter()
                    .filter_map(|name| Some((name.to_owned(), line["fields"].get(name)?.clone()))),
            );
            Value::Object(kept)
        })
        .collect();
    lines.reverse();
    lines
}
