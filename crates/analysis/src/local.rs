//! What analyses a change when nobody chose anything else. Both providers work offline.

use docket_domain::time::UnixMillis;

use crate::checks::ChecksProvider;
use crate::mock::MockProvider;
use crate::provider::{AnalysisProvider, AnalysisRequest, ProviderSession};

/// The written review for the demo change, and Docket's own checks for every other.
#[derive(Clone, Copy, Debug)]
pub struct LocalProvider {
    pub demo: MockProvider,
}

impl AnalysisProvider for LocalProvider {
    fn sends_code_elsewhere(&self) -> bool {
        false
    }

    fn start(&self, request: AnalysisRequest<'_>, now: UnixMillis) -> Box<dyn ProviderSession> {
        if MockProvider::knows(&request.change.snapshot.head) {
            self.demo.start(request, now)
        } else {
            ChecksProvider.start(request, now)
        }
    }
}
