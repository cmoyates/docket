//! Runs an analysis: asks a provider, and admits only what holds up against the snapshot.

mod context;
mod intake;
mod mock;
mod provider;
mod sidecar;

pub use context::{MAX_CONTEXT_BYTES, ProviderContext, REDACTED, select};
pub use intake::{IntakeStep, ProtocolViolation, RunIntake};
pub use mock::{MockBehavior, MockProvider};
pub use provider::{AnalysisProvider, AnalysisRequest, ProviderSession, SessionEvent};
pub use sidecar::{SidecarCommand, SidecarLimits, SidecarProvider};
