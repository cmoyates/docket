//! What Docket needs from a provider: a session it can poll and cancel, whether the provider is
//! in this process or behind a pipe.

use std::fmt::Debug;

use docket_domain::id::{ReviewId, RunId};
use docket_domain::run::FailureCategory;
use docket_domain::time::UnixMillis;
use docket_git::LoadedSnapshot;

/// What to analyse.
#[derive(Clone, Copy, Debug)]
pub struct AnalysisRequest<'a> {
    pub review_id: &'a ReviewId,
    pub run_id: &'a RunId,
    pub change: &'a LoadedSnapshot,
}

/// Starts analyses.
pub trait AnalysisProvider: Debug {
    /// Whether the change leaves this machine when this provider analyses it.
    fn sends_code_elsewhere(&self) -> bool;

    /// Starts one analysis. A provider that can't start says so through the session.
    fn start(&self, request: AnalysisRequest<'_>, now: UnixMillis) -> Box<dyn ProviderSession>;
}

/// Something a session produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    /// One encoded [`docket_domain::protocol::ProviderEvent`], not yet checked.
    Message(Vec<u8>),
    /// The session is over and nothing more will come.
    Closed(FailureCategory),
}

/// One analysis in progress. Dropping it stops it.
pub trait ProviderSession: Debug {
    /// What arrived since the last call. Never blocks.
    fn poll(&mut self, now: UnixMillis) -> Vec<SessionEvent>;

    /// Asks the provider to stop. Docket doesn't wait for the answer.
    fn cancel(&mut self);
}
