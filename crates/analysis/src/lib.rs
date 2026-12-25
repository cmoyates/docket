//! Runs an analysis: asks a provider, and admits only what holds up against the snapshot.

mod checks;
mod context;
mod intake;
mod local;
mod mock;
mod provider;
mod sidecar;

pub use checks::ChecksProvider;
pub use context::{MAX_CONTEXT_BYTES, ProviderContext, REDACTED, select};
pub use intake::{IntakeStep, ProtocolViolation, RunIntake};
pub use local::LocalProvider;
pub use mock::{MockBehavior, MockProvider};
pub use provider::{AnalysisProvider, AnalysisRequest, ProviderSession, SessionEvent};
pub use sidecar::{SidecarCommand, SidecarLimits, SidecarProvider};
