//! Runs an analysis: asks a provider, and admits only what holds up against the snapshot.

mod intake;
mod mock;
mod provider;

pub use intake::{IntakeStep, ProtocolViolation, RunIntake};
pub use mock::{MockBehavior, MockProvider};
pub use provider::{AnalysisProvider, AnalysisRequest, ProviderSession, SessionEvent};
