//! A provider that replays a written review of the demo change: no model, no network, and the
//! same result every time. It can also misbehave on request.

use std::collections::BTreeMap;

use docket_domain::path::ObjectId;
use docket_domain::protocol::MAX_MESSAGE_BYTES;
use docket_domain::run::FailureCategory;
use docket_domain::time::UnixMillis;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::provider::{AnalysisProvider, AnalysisRequest, ProviderSession, SessionEvent};

const SCRIPT: &str = include_str!("../../../fixtures/analysis/auth-regression.json");

/// How the mock plays its script. The numbers count events from the start of the run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MockBehavior {
    #[default]
    Normal,
    /// Reports a retryable failure in place of this event.
    FailsAt(usize),
    /// Goes silent before this event, and ignores a cancellation.
    StallsAt(usize),
    /// Ends without a word before this event, as a crash would.
    CrashesAt(usize),
    /// Sends something that isn't the protocol in place of this event.
    TalksNonsenseAt(usize),
    /// Sends a message over the size limit in place of this event.
    FloodsAt(usize),
    /// Delivers every message twice.
    RepeatsItself,
    /// Proposes a panel with a component that isn't in the catalog.
    BreaksItsPanel,
}

/// The deterministic provider.
#[derive(Clone, Copy, Debug)]
pub struct MockProvider {
    behavior: MockBehavior,
    /// The pause before each event, in milliseconds.
    pace: i64,
}

#[derive(Deserialize)]
struct Script {
    /// For each head the script fits, how far down each file's lines have moved.
    heads: BTreeMap<String, BTreeMap<String, u64>>,
    events: Vec<ScriptedEvent>,
}

#[derive(Clone, Deserialize)]
struct ScriptedEvent {
    kind: String,
    payload: Value,
}

impl MockProvider {
    pub const fn new(behavior: MockBehavior, pace: i64) -> Self {
        Self { behavior, pace }
    }

    /// Whether the script is about this change.
    pub fn knows(head: &ObjectId) -> bool {
        serde_json::from_str::<Script>(SCRIPT)
            .is_ok_and(|script| script.heads.contains_key(head.as_str()))
    }

    /// The script's events for this change.
    fn events(&self, head: &str) -> Vec<ScriptedEvent> {
        let failure = |message: &str, retryable: bool| ScriptedEvent {
            kind: "run.failed".to_owned(),
            payload: json!({ "category": "rejected", "message": message, "retryable": retryable }),
        };
        let Ok(mut script) = serde_json::from_str::<Script>(SCRIPT) else {
            return vec![failure("The demo script is damaged.", false)];
        };
        let Some(shifts) = script.heads.get(head) else {
            return vec![failure(
                "The demo provider only knows the demo change. You can still review by hand.",
                false,
            )];
        };
        for event in &mut script.events {
            let payload = &mut event.payload;
            let shift = payload["path"]
                .as_str()
                .filter(|_| payload["side"] == "new")
                .and_then(|path| shifts.get(path));
            if let Some(shift) = shift {
                for line in ["startLine", "endLine"] {
                    if let Some(number) = payload["lines"][line].as_u64() {
                        payload["lines"][line] = json!(number + shift);
                    }
                }
            }
            if self.behavior == MockBehavior::BreaksItsPanel && event.kind == "surface.proposed" {
                payload["document"]["components"][1]["component"] =
                    json!({ "type": "script", "source": "alert('hello')" });
            }
        }
        if let MockBehavior::FailsAt(index) = self.behavior {
            script.events.truncate(index);
            script
                .events
                .push(failure("The demo provider was asked to fail.", true));
        }
        script.events
    }
}

impl AnalysisProvider for MockProvider {
    fn sends_code_elsewhere(&self) -> bool {
        false
    }

    fn start(&self, request: AnalysisRequest<'_>, now: UnixMillis) -> Box<dyn ProviderSession> {
        let snapshot = &request.change.snapshot;
        let messages = self
            .events(snapshot.head.as_str())
            .into_iter()
            .enumerate()
            .map(|(sequence, event)| {
                let message = json!({
                    "protocolVersion": "1.0",
                    "eventId": format!("{}:{sequence}", request.run_id),
                    "reviewId": request.review_id,
                    "runId": request.run_id,
                    "sequence": sequence,
                    "snapshot": { "baseSha": snapshot.base, "headSha": snapshot.head },
                    "kind": event.kind,
                    "payload": event.payload,
                });
                SessionEvent::Message(message.to_string().into_bytes())
            });
        let mut events: Vec<SessionEvent> = messages.collect();
        let mut stalls = false;
        match self.behavior {
            MockBehavior::StallsAt(index) => {
                events.truncate(index);
                stalls = true;
            }
            MockBehavior::CrashesAt(index) => {
                events.truncate(index);
                events.push(SessionEvent::Closed(FailureCategory::Unavailable));
            }
            MockBehavior::TalksNonsenseAt(index) => {
                events.truncate(index);
                events.push(SessionEvent::Message(b"<html>502</html>".to_vec()));
            }
            MockBehavior::FloodsAt(index) => {
                events.truncate(index);
                events.push(SessionEvent::Message(vec![b' '; MAX_MESSAGE_BYTES + 1]));
            }
            MockBehavior::RepeatsItself => {
                events = events
                    .into_iter()
                    .flat_map(|event| [event.clone(), event])
                    .collect();
            }
            MockBehavior::Normal | MockBehavior::FailsAt(_) | MockBehavior::BreaksItsPanel => {}
        }
        Box::new(MockSession {
            events: events.into(),
            next_at: now.0.saturating_add(self.pace),
            pace: self.pace,
            stalls,
        })
    }
}

#[derive(Debug)]
struct MockSession {
    events: std::collections::VecDeque<SessionEvent>,
    next_at: i64,
    pace: i64,
    stalls: bool,
}

impl ProviderSession for MockSession {
    fn poll(&mut self, now: UnixMillis) -> Vec<SessionEvent> {
        let mut due = Vec::new();
        while now.0 >= self.next_at
            && let Some(event) = self.events.pop_front()
        {
            due.push(event);
            self.next_at = self.next_at.saturating_add(self.pace);
        }
        due
    }

    fn cancel(&mut self) {
        if !self.stalls {
            self.events.clear();
        }
    }
}
