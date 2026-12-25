//! The cross-language contract (ADR 0005): the committed JSON Schema matches these types, and
//! the shared fixtures decode as they say.

use std::path::{Path, PathBuf};

use docket_domain::orchestrator::{Greeting, HostMessage};
use docket_domain::protocol::ProviderEvent;
use docket_surfaces::SurfaceDocument;
use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde_json::Value;

/// Everything that crosses the boundary, so that one document holds all definitions.
#[derive(JsonSchema)]
#[expect(dead_code, reason = "it exists for its schema")]
struct Contract {
    greeting: Greeting,
    host_message: HostMessage,
    provider_event: ProviderEvent,
    surface_document: SurfaceDocument,
}

#[cfg(test)]
mod support {
    use super::*;

    pub(super) fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    pub(super) fn schema() -> String {
        let schema = SchemaSettings::draft2020_12()
            .into_generator()
            .into_root_schema_for::<Contract>();
        let mut text = serde_json::to_string_pretty(&schema).expect("serializes");
        text.push('\n');
        text
    }

    pub(super) fn cases(name: &str) -> Vec<Value> {
        let path = root().join("fixtures/contract").join(name);
        let text = std::fs::read(path).expect("the fixture is there");
        serde_json::from_slice(&text).expect("the fixture is JSON")
    }

    /// Whether each case decodes as its `valid` field says. Cases with `rustOnly` break a rule
    /// that JSON Schema can't express, and are refused here even so.
    pub(super) fn check(name: &str, accepts: impl Fn(&Value) -> bool) {
        for case in cases(name) {
            let expected = case["valid"].as_bool().expect("a verdict");
            assert_eq!(accepts(&case["value"]), expected, "{}", case["name"]);
        }
    }
}

/// Run `just update-contract` after changing the protocol.
#[test]
fn the_committed_schema_is_current() {
    let path = support::root().join("packages/contracts/schema/contract.schema.json");
    let schema = support::schema();
    if std::env::var_os("DOCKET_UPDATE_CONTRACT").is_some() {
        std::fs::write(&path, &schema).expect("writes");
    }
    let committed: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("the schema is there"))
            .expect("the schema is JSON");
    let current: Value = serde_json::from_str(&schema).expect("JSON");
    assert!(committed == current, "run `just update-contract`");
}

#[test]
fn provider_events_decode_as_the_fixtures_say() {
    support::check("provider-events.json", |value| {
        ProviderEvent::decode(value.to_string().as_bytes()).is_ok()
    });
}

#[test]
fn surface_documents_decode_as_the_fixtures_say() {
    support::check("surface-documents.json", |value| {
        docket_surfaces::parse(value).is_ok()
    });
}
