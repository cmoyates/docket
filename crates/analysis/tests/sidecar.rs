//! The supervisor against processes that behave badly, and against the real orchestrator.
#![cfg(unix)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use docket_analysis::{
    AnalysisProvider as _, AnalysisRequest, IntakeStep, ProviderSession, RunIntake, SessionEvent,
    SidecarCommand, SidecarLimits, SidecarProvider,
};
use docket_domain::id::{ReviewId, RunId};
use docket_domain::run::{FailureCategory, RunStatus};
use docket_domain::time::UnixMillis;
use docket_evidence::EvidenceSource;
use docket_fixtures::auth_regression;
use docket_git::{LoadedSnapshot, Repository};

const GREETING: &str = r#"{"protocolVersion":"1.0","provider":"fake","sendsCodeElsewhere":false}"#;

#[cfg(test)]
mod support {
    use super::*;

    pub(super) fn change() -> LoadedSnapshot {
        let directory = tempfile::tempdir().expect("temporary directory");
        auth_regression::build(directory.path()).expect("builds");
        Repository::open(directory.path())
            .expect("opens")
            .snapshot(
                auth_regression::BASE_BRANCH,
                auth_regression::HEAD_BRANCH,
                UnixMillis(0),
            )
            .expect("snapshots")
    }

    pub(super) fn ids() -> (ReviewId, RunId) {
        (
            ReviewId::new("review_1").expect("valid"),
            RunId::new("run_1").expect("valid"),
        )
    }

    pub(super) fn start(program: &str, arguments: &[&str]) -> Box<dyn ProviderSession> {
        let command = SidecarCommand {
            program: PathBuf::from(program),
            arguments: arguments.iter().map(|text| (*text).to_owned()).collect(),
        };
        let limits = SidecarLimits {
            greeting: Duration::from_millis(1_500),
            exit: Duration::from_millis(200),
        };
        let (review_id, run_id) = ids();
        SidecarProvider::new(command, limits).start(
            AnalysisRequest {
                review_id: &review_id,
                run_id: &run_id,
                change: &change(),
            },
            UnixMillis(0),
        )
    }

    /// A process that runs this shell script.
    pub(super) fn shell(script: &str) -> Box<dyn ProviderSession> {
        start("sh", &["-c", script])
    }

    /// Everything the session produces until it closes.
    pub(super) fn drain(session: &mut dyn ProviderSession) -> Vec<SessionEvent> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut events = Vec::new();
        while Instant::now() < deadline {
            events.extend(session.poll(UnixMillis(0)));
            if matches!(events.last(), Some(SessionEvent::Closed(_))) {
                return events;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the session never closed: {} events", events.len());
    }

    pub(super) fn ending(session: &mut dyn ProviderSession) -> FailureCategory {
        match drain(session).last() {
            Some(SessionEvent::Closed(category)) => *category,
            other => panic!("the session didn't close: {other:?}"),
        }
    }
}

use support::{drain, ending, shell};

#[test]
fn a_missing_program_is_unavailable() {
    let mut session = support::start("/no/such/orchestrator", &[]);
    assert_eq!(ending(&mut *session), FailureCategory::Unavailable);
    assert_eq!(session.poll(UnixMillis(0)), [], "it is reported once");
}

#[test]
fn a_process_must_greet_in_time_and_in_the_protocol() {
    let ending = |script: &str| ending(&mut *shell(script));
    assert_eq!(ending("exec sleep 30"), FailureCategory::Timeout);
    assert_eq!(ending("exit 0"), FailureCategory::Unavailable);
    assert_eq!(
        ending("echo hello; exec sleep 30"),
        FailureCategory::Protocol
    );
    let newer = GREETING.replace("1.0", "2.0");
    assert_eq!(
        ending(&format!("echo '{newer}'; exec sleep 30")),
        FailureCategory::Protocol
    );
}

#[test]
fn a_provider_that_would_send_code_away_gets_nothing() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let received = folder.path().join("received");
    let greeting = GREETING.replace("false", "true");
    let mut session = shell(&format!("echo '{greeting}'; cat > {}", received.display()));
    assert_eq!(ending(&mut *session), FailureCategory::Rejected);
    drop(session);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(std::fs::read(&received).expect("the process ran"), b"");
}

#[test]
fn a_crash_ends_the_session() {
    let mut session = shell(&format!(
        "echo '{GREETING}'; read request; echo one; kill -9 $$"
    ));
    assert_eq!(
        drain(&mut *session),
        [
            SessionEvent::Message(b"one".to_vec()),
            SessionEvent::Closed(FailureCategory::Unavailable)
        ]
    );
}

#[test]
fn an_endless_line_is_cut_off_at_the_limit() {
    let mut session = shell(&format!(
        "echo '{GREETING}'; read request; exec tr '\\0' x < /dev/zero"
    ));
    let events = drain(&mut *session);
    let [SessionEvent::Message(flood), SessionEvent::Closed(_)] = &events[..] else {
        panic!("{} events", events.len());
    };
    assert!(flood.len() <= docket_domain::protocol::MAX_MESSAGE_BYTES + 2);
}

#[test]
fn a_process_that_ignores_everything_is_killed() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let pid_file = folder.path().join("pid");
    let mut session = shell(&format!(
        "trap '' TERM HUP INT; echo $$ > {}; echo '{GREETING}'; while :; do sleep 0.05; done",
        pid_file.display()
    ));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !pid_file.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    session.poll(UnixMillis(0));
    session.cancel();
    let dropped = Instant::now();
    drop(session);
    assert!(
        dropped.elapsed() < Duration::from_millis(100),
        "dropping doesn't wait for the process"
    );
    let pid = std::fs::read_to_string(&pid_file).expect("the process ran");
    let alive = || {
        std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .expect("kill runs")
            .success()
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while alive() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!alive());
}

/// The whole way: Rust supervisor, Bun, Effect, and back through the intake.
#[test]
fn the_real_orchestrator_reviews_the_demo() {
    let main = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packages/orchestrator/src/main.ts"
    );
    let mut session = support::start("bun", &[main]);
    let change = support::change();
    let source = EvidenceSource {
        snapshot: &change.snapshot,
        texts: &change.sources,
    };
    let (review_id, run_id) = support::ids();
    let mut intake = RunIntake::new(
        review_id,
        run_id,
        change.snapshot.base.clone(),
        change.snapshot.head.clone(),
    );
    let mut findings = 0;
    let mut completed = false;
    for event in drain(&mut *session) {
        if let SessionEvent::Message(message) = event {
            match intake.accept(&message, &source, UnixMillis(0)) {
                Ok(IntakeStep::Finding(_)) => findings += 1,
                Ok(IntakeStep::Finished(status)) => {
                    completed = matches!(status, RunStatus::Completed { .. });
                }
                Ok(_) => {}
                Err(violation) => panic!("{violation}"),
            }
        }
    }
    assert_eq!((findings, completed), (4, true));
}
