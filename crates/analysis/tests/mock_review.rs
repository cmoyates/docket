//! The mock provider's review of the fixture, through the same intake a real provider gets.

use docket_analysis::{
    AnalysisProvider as _, AnalysisRequest, IntakeStep, MockBehavior, MockProvider,
    ProtocolViolation, RunIntake, SessionEvent,
};
use docket_domain::anchor::AnchorPrecision;
use docket_domain::finding::{Finding, Support};
use docket_domain::id::{ReviewId, RunId};
use docket_domain::protocol::DecodeError;
use docket_domain::run::{FailureCategory, RunStatus};
use docket_domain::time::UnixMillis;
use docket_evidence::EvidenceSource;
use docket_fixtures::auth_regression;
use docket_git::{LoadedSnapshot, Repository};

#[cfg(test)]
mod support {
    use super::*;

    pub(super) fn change(head: &str) -> LoadedSnapshot {
        let directory = tempfile::tempdir().expect("temporary directory");
        auth_regression::build(directory.path()).expect("builds");
        Repository::open(directory.path())
            .expect("opens")
            .snapshot(auth_regression::BASE_BRANCH, head, UnixMillis(0))
            .expect("snapshots")
    }

    /// Everything the intake makes of one run, up to the first violation or the session's end.
    pub(super) fn run(
        change: &LoadedSnapshot,
        run: &str,
        behavior: MockBehavior,
    ) -> (Vec<IntakeStep>, Option<ProtocolViolation>) {
        let review_id = ReviewId::new("review_1").expect("valid");
        let run_id = RunId::new(run).expect("valid");
        let snapshot = &change.snapshot;
        let source = EvidenceSource {
            snapshot,
            texts: &change.sources,
        };
        let request = AnalysisRequest {
            review_id: &review_id,
            run_id: &run_id,
            change,
        };
        let mut session = MockProvider::new(behavior, 0).start(request, UnixMillis(0));
        let mut intake = RunIntake::new(
            review_id.clone(),
            run_id.clone(),
            snapshot.base.clone(),
            snapshot.head.clone(),
        );
        let mut steps = Vec::new();
        for event in session.poll(UnixMillis(0)) {
            match event {
                SessionEvent::Message(message) => {
                    match intake.accept(&message, &source, UnixMillis(0)) {
                        Ok(step) => steps.push(step),
                        Err(violation) => return (steps, Some(violation)),
                    }
                }
                SessionEvent::Closed(_) => break,
            }
        }
        (steps, None)
    }

    pub(super) fn findings(steps: &[IntakeStep]) -> Vec<&Finding> {
        steps
            .iter()
            .filter_map(|step| match step {
                IntakeStep::Finding(finding) => Some(finding),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn every_citation_in_the_script_is_exact_in_both_heads() {
    for head in [
        auth_regression::HEAD_BRANCH,
        auth_regression::REWRITTEN_BRANCH,
    ] {
        let (steps, violation) =
            support::run(&support::change(head), "run_1", MockBehavior::Normal);
        assert_eq!(violation, None);
        let precisions: Vec<AnchorPrecision> = steps
            .iter()
            .filter_map(|step| match step {
                IntakeStep::Evidence(evidence) => Some(evidence.anchor.precision),
                _ => None,
            })
            .collect();
        assert_eq!(precisions, [AnchorPrecision::Exact; 7]);
        assert!(matches!(
            steps.last(),
            Some(IntakeStep::Finished(RunStatus::Completed { .. }))
        ));
        assert!(steps.iter().any(|step| matches!(
            step,
            IntakeStep::Surface {
                document: Ok(_),
                ..
            }
        )));
    }
}

#[test]
fn a_finding_without_evidence_is_marked_unsupported() {
    let change = support::change(auth_regression::HEAD_BRANCH);
    let (steps, _) = support::run(&change, "run_1", MockBehavior::Normal);
    let support: Vec<Support> = support::findings(&steps)
        .iter()
        .map(|finding| finding.support)
        .collect();
    assert_eq!(
        support,
        [
            Support::Linked,
            Support::Linked,
            Support::Linked,
            Support::Unsupported
        ]
    );
}

#[test]
fn findings_keep_their_identity_across_runs_and_a_force_push() {
    let ids = |head, run| -> Vec<_> {
        let (steps, _) = support::run(&support::change(head), run, MockBehavior::Normal);
        support::findings(&steps)
            .iter()
            .map(|finding| finding.id.clone())
            .collect()
    };
    let first = ids(auth_regression::HEAD_BRANCH, "run_1");
    assert_eq!(first, ids(auth_regression::HEAD_BRANCH, "run_2"));
    assert_eq!(first, ids(auth_regression::REWRITTEN_BRANCH, "run_3"));
}

#[test]
fn repeated_deliveries_change_nothing() {
    let change = support::change(auth_regression::HEAD_BRANCH);
    let (once, _) = support::run(&change, "run_1", MockBehavior::Normal);
    let (mut twice, violation) = support::run(&change, "run_1", MockBehavior::RepeatsItself);
    twice.retain(|step| *step != IntakeStep::Nothing);
    assert_eq!((once, None), (twice, violation));
}

#[test]
fn a_panel_outside_the_catalog_is_refused_without_ending_the_run() {
    let change = support::change(auth_regression::HEAD_BRANCH);
    let (steps, violation) = support::run(&change, "run_1", MockBehavior::BreaksItsPanel);
    assert_eq!(violation, None);
    assert!(steps.iter().any(|step| matches!(
        step,
        IntakeStep::Surface {
            document: Err(_),
            ..
        }
    )));
    assert!(matches!(
        steps.last(),
        Some(IntakeStep::Finished(RunStatus::Completed { .. }))
    ));
}

#[test]
fn garbage_and_floods_are_violations() {
    let change = support::change(auth_regression::HEAD_BRANCH);
    let violation = |behavior| support::run(&change, "run_1", behavior).1;
    assert!(matches!(
        violation(MockBehavior::TalksNonsenseAt(3)),
        Some(ProtocolViolation::Decode(
            DecodeError::MalformedEnvelope { .. }
        ))
    ));
    assert!(matches!(
        violation(MockBehavior::FloodsAt(3)),
        Some(ProtocolViolation::Decode(DecodeError::TooLarge { .. }))
    ));
}

#[test]
fn messages_out_of_order_or_from_elsewhere_are_violations() {
    let change = support::change(auth_regression::HEAD_BRANCH);
    let source = EvidenceSource {
        snapshot: &change.snapshot,
        texts: &change.sources,
    };
    let accept = |edit: fn(&mut serde_json::Value)| {
        let mut message = serde_json::json!({
            "protocolVersion": "1.0", "eventId": "e", "reviewId": "review_1", "runId": "run_1",
            "sequence": 0, "kind": "run.progress",
            "snapshot": { "baseSha": change.snapshot.base, "headSha": change.snapshot.head },
            "payload": { "stage": "reviewing", "completed": 0, "total": 1 },
        });
        edit(&mut message);
        RunIntake::new(
            ReviewId::new("review_1").expect("valid"),
            RunId::new("run_1").expect("valid"),
            change.snapshot.base.clone(),
            change.snapshot.head.clone(),
        )
        .accept(message.to_string().as_bytes(), &source, UnixMillis(0))
        .expect_err("a violation")
    };
    assert_eq!(accept(|_| ()), ProtocolViolation::NotStarted);
    assert_eq!(
        accept(|message| message["sequence"] = 4.into()),
        ProtocolViolation::SequenceGap {
            expected: 0,
            actual: 4
        }
    );
    assert_eq!(
        accept(|message| message["runId"] = "run_9".into()),
        ProtocolViolation::WrongRun
    );
    assert_eq!(
        accept(|message| message["snapshot"]["headSha"] = "0".repeat(40).into()),
        ProtocolViolation::WrongSnapshot
    );
}

#[test]
fn an_unknown_change_is_declined_instead_of_invented() {
    let mut change = support::change(auth_regression::HEAD_BRANCH);
    change.snapshot.head = change.snapshot.base.clone();
    let (steps, _) = support::run(&change, "run_1", MockBehavior::Normal);
    assert!(matches!(
        &steps[..],
        [IntakeStep::Finished(RunStatus::Failed {
            category: FailureCategory::Rejected,
            retryable: false,
            ..
        })]
    ));
}
