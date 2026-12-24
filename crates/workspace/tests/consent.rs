//! A provider that sends code away gets none until there is a way to ask.

use docket_analysis::{AnalysisProvider, AnalysisRequest, ProviderSession};
use docket_domain::time::UnixMillis;
use docket_workspace::{Command, Model, Screen};

#[cfg(test)]
mod support {
    use super::*;

    #[derive(Debug)]
    pub(super) struct RemoteProvider;

    impl AnalysisProvider for RemoteProvider {
        fn sends_code_elsewhere(&self) -> bool {
            true
        }

        fn start(&self, _: AnalysisRequest<'_>, _: UnixMillis) -> Box<dyn ProviderSession> {
            panic!("a remote provider must not be started");
        }
    }
}

#[test]
fn a_remote_provider_is_never_started() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut model = Model::open(
        folder.path(),
        Box::new(support::RemoteProvider),
        UnixMillis(0),
    )
    .expect("opens");
    model.dispatch(Command::OpenDemo);
    model.dispatch(Command::StartAnalysis);
    let Screen::Review(review) = model.screen() else {
        panic!("the review stays open");
    };
    assert!(review.notice.is_some());
    assert_eq!(review.status, "New");
}
