//! Docket's review vocabulary: identifiers, snapshots, anchors, evidence, findings, runs,
//! decisions and the provider protocol. Pure data and rules, with no I/O and no UI.
//!
//! These types are the single authority for the cross-process contract (ADR 0005).

pub mod anchor;
pub mod decision;
pub mod digest;
pub mod evidence;
pub mod finding;
pub mod id;
pub mod orchestrator;
pub mod path;
pub mod protocol;
pub mod review;
pub mod run;
pub mod snapshot;
pub mod source;
pub mod text;
pub mod time;
