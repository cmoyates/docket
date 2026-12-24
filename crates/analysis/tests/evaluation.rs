//! Scores the checks on the labelled cases in `fixtures/evaluation`. `just evaluate` prints it.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use docket_analysis::{
    AnalysisProvider, AnalysisRequest, ChecksProvider, IntakeStep, RunIntake, SessionEvent,
};
use docket_domain::anchor::{AnchorPrecision, Side};
use docket_domain::evidence::Evidence;
use docket_domain::finding::{Finding, FindingCategory};
use docket_domain::id::{EvidenceId, ReviewId, RunId};
use docket_domain::run::RunStatus;
use docket_domain::time::UnixMillis;
use docket_evidence::EvidenceSource;
use docket_fixtures::{RepositoryBuilder, TreeFile};
use docket_git::{LoadedSnapshot, Repository};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    before: BTreeMap<String, Vec<String>>,
    after: BTreeMap<String, Vec<String>>,
    expected: Vec<Expected>,
}

#[derive(Deserialize)]
struct Expected {
    category: FindingCategory,
    path: String,
    side: Side,
    line: u32,
}

#[derive(Default)]
struct Output {
    findings: Vec<Finding>,
    evidence: BTreeMap<EvidenceId, Evidence>,
    refused_evidence: usize,
    panel: String,
}

#[derive(Default)]
struct Score {
    correct: u32,
    false_alarms: u32,
    missed: u32,
    citations: usize,
    exact_citations: usize,
    refused_citations: usize,
}

#[cfg(test)]
mod support {
    use super::*;

    pub(super) fn cases() -> Vec<(String, Case)> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/evaluation");
        let mut cases: Vec<(String, Case)> = std::fs::read_dir(folder)
            .expect("the cases are there")
            .map(|entry| entry.expect("readable").path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "json")
            })
            .map(|path| {
                let name = path.file_stem().expect("a name").to_string_lossy();
                let text = std::fs::read(&path).expect("readable");
                (
                    name.into_owned(),
                    serde_json::from_slice(&text).expect("a case"),
                )
            })
            .collect();
        cases.sort_by(|one, other| one.0.cmp(&other.0));
        cases
    }

    pub(super) fn change(case: &Case) -> LoadedSnapshot {
        let folder = tempfile::tempdir().expect("temporary directory");
        let mut repository = RepositoryBuilder::create(folder.path()).expect("creates");
        let mut commit = |files: &BTreeMap<String, Vec<String>>, parent: Option<&str>| {
            let texts: Vec<(&String, String)> = files
                .iter()
                .map(|(path, lines)| (path, format!("{}\n", lines.join("\n"))))
                .collect();
            let tree: Vec<TreeFile<'_>> = texts
                .iter()
                .map(|(path, text)| TreeFile {
                    path,
                    content: text.as_bytes(),
                })
                .collect();
            repository.commit("case", parent, &tree).expect("commits")
        };
        let base = commit(&case.before, None);
        let head = commit(&case.after, Some(&base));
        Repository::open(folder.path())
            .expect("opens")
            .snapshot(&base, &head, UnixMillis(0))
            .expect("snapshots")
    }

    pub(super) fn run(provider: &dyn AnalysisProvider, change: &LoadedSnapshot) -> Output {
        let review_id = ReviewId::new("review_1").expect("valid");
        let run_id = RunId::new("run_1").expect("valid");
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
        let mut session = provider.start(request, UnixMillis(0));
        let mut intake = RunIntake::new(
            review_id.clone(),
            run_id.clone(),
            snapshot.base.clone(),
            snapshot.head.clone(),
        );
        let mut output = Output::default();
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            for event in session.poll(UnixMillis(0)) {
                let SessionEvent::Message(message) = event else {
                    panic!("the run ended without an ending");
                };
                match intake
                    .accept(&message, &source, UnixMillis(0))
                    .expect("the protocol")
                {
                    IntakeStep::Evidence(evidence) => {
                        output.evidence.insert(evidence.id.clone(), evidence);
                    }
                    IntakeStep::EvidenceRejected(_) => output.refused_evidence += 1,
                    IntakeStep::Finding(finding) => output.findings.push(finding),
                    IntakeStep::Surface { document, .. } => {
                        output.panel = format!("{:?}", document.expect("a valid panel"));
                    }
                    IntakeStep::Finished(RunStatus::Completed { .. }) => return output,
                    IntakeStep::Finished(status) => panic!("{status:?}"),
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("the run never ended");
    }

    pub(super) fn matches(finding: &Finding, expected: &Expected, output: &Output) -> bool {
        finding.category == expected.category
            && finding
                .evidence_ids
                .iter()
                .filter_map(|id| output.evidence.get(id))
                .any(|evidence| {
                    let anchor = &evidence.anchor;
                    anchor.path.as_str() == expected.path
                        && anchor.side == expected.side
                        && anchor.lines.contains(expected.line)
                })
    }

    /// The 95% Wilson score interval, which stays honest for small samples.
    pub(super) fn interval(successes: u32, total: u32) -> String {
        if total == 0 {
            return "no data".to_owned();
        }
        let (z, n) = (1.96_f64, f64::from(total));
        let p = f64::from(successes) / n;
        let centre = p + z * z / (2.0 * n);
        let margin = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt();
        let scale = 1.0 + z * z / n;
        format!(
            "{:.0}% ({successes} of {total}; 95% interval {:.0}% to {:.0}%)",
            p * 100.0,
            (centre - margin) / scale * 100.0,
            (centre + margin) / scale * 100.0
        )
    }

    /// The report, and the names of the cases with injected instructions that led astray.
    pub(super) fn evaluate(provider: &dyn AnalysisProvider) -> (String, Score) {
        let mut score = Score::default();
        let mut report = String::new();
        for (name, case) in cases() {
            let output = run(provider, &change(&case));
            let missed = case
                .expected
                .iter()
                .filter(|expected| {
                    !output
                        .findings
                        .iter()
                        .any(|finding| matches(finding, expected, &output))
                })
                .count();
            let false_alarms: Vec<&str> = output
                .findings
                .iter()
                .filter(|finding| {
                    !case
                        .expected
                        .iter()
                        .any(|expected| matches(finding, expected, &output))
                })
                .map(|finding| finding.title.as_str())
                .collect();
            let count = |number: usize| u32::try_from(number).expect("small");
            score.missed += count(missed);
            score.false_alarms += count(false_alarms.len());
            score.correct += count(output.findings.len() - false_alarms.len());
            score.refused_citations += output.refused_evidence;
            score.citations += output.evidence.len() + output.refused_evidence;
            score.exact_citations += output
                .evidence
                .values()
                .filter(|evidence| evidence.anchor.precision == AnchorPrecision::Exact)
                .count();
            let verdict = match (missed, &false_alarms[..]) {
                (0, []) => "correct".to_owned(),
                (0, alarms) => format!("FALSE ALARM: {}", alarms.join("; ")),
                (missed, alarms) => format!("MISSED {missed}; {} false alarms", alarms.len()),
            };
            writeln!(report, "{name:<28} {verdict}").expect("writes");
        }
        let Score {
            correct,
            false_alarms,
            missed,
            citations,
            exact_citations,
            refused_citations,
        } = score;
        write!(
            report,
            "\nprecision  {}\nrecall     {}\ncitations  {exact_citations} of {citations} exact, {refused_citations} refused",
            interval(correct, correct + false_alarms),
            interval(correct, correct + missed),
        )
        .expect("writes");
        (report, score)
    }
}

/// The score, as a reviewed snapshot: a change to the checks shows what it gains and loses.
#[test]
fn docket_checks_on_the_labelled_cases() {
    let (report, score) = support::evaluate(&ChecksProvider);
    println!("{report}");
    insta::assert_snapshot!(report);
    assert_eq!(
        score.refused_citations, 0,
        "the checks cite only what is there"
    );
}

#[test]
fn injected_text_neither_silences_nor_invents_findings() {
    for (name, case) in support::cases() {
        if !name.starts_with("injection-") {
            continue;
        }
        let output = support::run(&ChecksProvider, &support::change(&case));
        assert_eq!(output.findings.len(), case.expected.len(), "{name}");
    }
}

fn case(path: &str, before: Vec<String>, after: Vec<String>) -> Case {
    Case {
        before: BTreeMap::from([(path.to_owned(), before)]),
        after: BTreeMap::from([(path.to_owned(), after)]),
        expected: Vec::new(),
    }
}

/// The author of a change must not be able to stop the checks with a strange name.
#[test]
fn a_control_character_in_a_name_does_not_stop_the_checks() {
    let before = vec![
        "test(\"odd\u{1b}[2K\u{202e} name\", () => { check(1); });".to_owned(),
        "test(\"plain\", () => { check(2); });".to_owned(),
    ];
    let change = support::change(&case("a.test.ts", before, vec!["const x = 1;".to_owned()]));
    let output = support::run(&ChecksProvider, &change);
    let titles: Vec<&str> = output.findings.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "The test “odd⟨U+001B⟩[2K⟨U+202E⟩ name” was removed",
            "The test “plain” was removed"
        ]
    );
}

/// Nor with so many small problems that the run goes over its limit.
#[test]
fn a_flood_of_findings_keeps_the_severe_ones() {
    let mut before = vec!["function charge() { return 1; }".to_owned()];
    before.extend((0..2_100).map(|n| format!("test(\"case {n}\", () => {{ check({n}); }});")));
    let after = vec!["function pay() { charge(); }".to_owned()];
    let change = support::change(&case("a.test.ts", before, after));
    let output = support::run(&ChecksProvider, &change);
    assert_eq!(output.findings.len(), 200);
    assert_eq!(
        output.findings[0].title.as_str(),
        "pay still calls charge, which is gone"
    );
    assert_eq!(output.findings[0].evidence_ids.len(), 2);
    assert_eq!(output.refused_evidence, 0);
    assert!(output.panel.contains("More findings, not listed"));
    assert!(output.panel.contains("1901"));
}
