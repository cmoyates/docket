//! Docket's own checks: a provider without a model. It compares syntax trees and reports a few
//! patterns that are often mistakes.
//!
//! It knows names and not types, so everything it says is a suggestion with a modest confidence,
//! and it goes through the same intake as any other provider's.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use docket_domain::anchor::{LineRange, Side};
use docket_domain::finding::{ConfidencePercent, FindingCategory, Severity};
use docket_domain::id::{EventId, ProviderRef, ReviewId, RunId};
use docket_domain::path::RepoPath;
use docket_domain::protocol::{
    Completion, EventBody, EvidenceProposal, FindingProposal, PROTOCOL_VERSION, ProviderEvent,
    SnapshotRef, SurfaceProposal,
};
use docket_domain::run::{FailureCategory, ProviderIdentity};
use docket_domain::text::{Name, Prose, Title, reveal_hidden_characters};
use docket_domain::time::UnixMillis;
use docket_evidence::MAX_EVIDENCE_LINES;
use docket_git::LoadedSnapshot;
use docket_semantic::{
    ChangeKind, FileSymbols, FileVersions, Language, Place, Symbol, SymbolChange, SymbolKind,
    compare, extract,
};
use serde_json::{Value, json};

use crate::provider::{AnalysisProvider, AnalysisRequest, ProviderSession, SessionEvent};

/// Runs the checks on their own thread.
#[derive(Clone, Copy, Debug)]
pub struct ChecksProvider;

impl AnalysisProvider for ChecksProvider {
    fn sends_code_elsewhere(&self) -> bool {
        false
    }

    fn start(&self, request: AnalysisRequest<'_>, _now: UnixMillis) -> Box<dyn ProviderSession> {
        let (sender, messages) = mpsc::channel();
        let change = request.change.clone();
        let (review_id, run_id) = (request.review_id.clone(), request.run_id.clone());
        thread::spawn(move || {
            for message in encode(&change, &review_id, &run_id, check(&change)) {
                if sender.send(message).is_err() {
                    return;
                }
            }
        });
        Box::new(ChecksSession {
            messages: Some(messages),
        })
    }
}

#[derive(Debug)]
struct ChecksSession {
    messages: Option<Receiver<Vec<u8>>>,
}

impl ProviderSession for ChecksSession {
    fn poll(&mut self, _now: UnixMillis) -> Vec<SessionEvent> {
        let Some(messages) = &self.messages else {
            return Vec::new();
        };
        let mut events = Vec::new();
        loop {
            match messages.try_recv() {
                Ok(message) => events.push(SessionEvent::Message(message)),
                Err(TryRecvError::Empty) => return events,
                Err(TryRecvError::Disconnected) => {
                    self.messages = None;
                    events.push(SessionEvent::Closed(FailureCategory::Internal));
                    return events;
                }
            }
        }
    }

    fn cancel(&mut self) {
        self.messages = None;
    }
}

/// Puts the run's events in their envelopes.
fn encode(
    change: &LoadedSnapshot,
    review_id: &ReviewId,
    run_id: &RunId,
    report: Option<Report>,
) -> Vec<Vec<u8>> {
    let identity = || {
        Some(ProviderIdentity {
            name: Name::new("Docket checks").ok()?,
            version: Name::new("1").ok()?,
            model: None,
            prompt_version: Name::new("none").ok()?,
        })
    };
    let (Some(identity), Some(report)) = (identity(), report) else {
        // The session then closes without an ending, which is reported as an internal failure.
        return Vec::new();
    };
    let mut bodies = vec![EventBody::RunStarted(identity)];
    bodies.extend(report.evidence.into_iter().map(EventBody::EvidenceProposed));
    bodies.extend(report.findings.into_iter().map(EventBody::FindingProposed));
    bodies.extend(report.surface.map(EventBody::SurfaceProposed));
    bodies.push(EventBody::RunCompleted(Completion { usage: None }));
    let snapshot = SnapshotRef {
        base_sha: change.snapshot.base.clone(),
        head_sha: change.snapshot.head.clone(),
    };
    (0..)
        .zip(bodies)
        .filter_map(|(sequence, body)| {
            serde_json::to_vec(&ProviderEvent {
                protocol_version: PROTOCOL_VERSION,
                event_id: EventId::new(format!("checks:{sequence}")).ok()?,
                review_id: review_id.clone(),
                run_id: run_id.clone(),
                sequence,
                snapshot: snapshot.clone(),
                body,
            })
            .ok()
        })
        .collect()
}

/// The most changed symbols that the panel lists.
const MAX_LISTED: usize = 40;

/// The most findings one run proposes. With two pieces of evidence each and the panel's own, a
/// run stays far below the number of events it may send.
const MAX_FINDINGS: usize = 200;

/// What the checks have to say about a change.
#[derive(Debug, Default)]
struct Report {
    evidence: Vec<EvidenceProposal>,
    /// How many pieces of evidence there have been, to name the next one.
    cited: usize,
    /// How many findings were left out.
    omitted: usize,
    findings: Vec<FindingProposal>,
    surface: Option<SurfaceProposal>,
    /// The names of symbols that a finding is about.
    suspects: BTreeSet<String>,
}

struct Observation<'a> {
    title: String,
    category: FindingCategory,
    severity: Severity,
    confidence: u8,
    claim: String,
    verification: &'a str,
    evidence: Vec<ProviderRef>,
}

impl Report {
    fn cite(
        &mut self,
        path: &RepoPath,
        side: Side,
        lines: LineRange,
        note: &str,
    ) -> Option<ProviderRef> {
        // A long function is cited by its beginning.
        let last = lines.end().min(lines.start() + MAX_EVIDENCE_LINES - 1);
        let reference = ProviderRef::new(format!("e{}", self.cited)).ok()?;
        self.cited += 1;
        self.evidence.push(EvidenceProposal {
            evidence_ref: reference.clone(),
            path: path.clone(),
            side,
            lines: LineRange::new(lines.start(), last).ok()?,
            quote: None,
            note: Prose::new(note).ok(),
        });
        Some(reference)
    }

    fn cite_place(&mut self, place: &Place, side: Side, note: &str) -> Option<ProviderRef> {
        self.cite(&place.path, side, place.lines, note)
    }

    fn observe(&mut self, observation: Observation<'_>) -> Option<()> {
        self.findings.push(FindingProposal {
            finding_ref: ProviderRef::new(format!("f{}", self.findings.len())).ok()?,
            title: Title::new(presentable(&observation.title, 200)).ok()?,
            category: observation.category,
            severity: observation.severity,
            confidence: ConfidencePercent::try_from(observation.confidence).ok()?,
            claim: Prose::new(presentable(&observation.claim, 4_000)).ok()?,
            hypothesis: None,
            evidence_refs: observation.evidence,
            suggested_verification: Prose::new(observation.verification).ok(),
        });
        Some(())
    }

    /// Leaves out the least severe findings above the limit, and the evidence only they cite.
    fn limit(&mut self) {
        if self.findings.len() <= MAX_FINDINGS {
            return;
        }
        self.omitted = self.findings.len() - MAX_FINDINGS;
        self.findings
            .sort_by_key(|finding| std::cmp::Reverse(finding.severity));
        self.findings.truncate(MAX_FINDINGS);
        let cited: BTreeSet<&ProviderRef> = self
            .findings
            .iter()
            .flat_map(|finding| &finding.evidence_refs)
            .collect();
        self.evidence
            .retain(|evidence| cited.contains(&evidence.evidence_ref));
    }
}

/// Text that may hold names from the change, without the characters that a title can't have.
/// Otherwise a strange name would end the run, and with it every other check.
fn presentable(text: &str, limit: usize) -> String {
    shorten(&reveal_hidden_characters(text), limit)
}

fn shorten(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// Everything the checks look at.
struct Subject {
    files: Vec<FileVersions>,
    changes: Vec<SymbolChange>,
}

impl Subject {
    fn new(change: &LoadedSnapshot) -> Self {
        let read = |path: Option<&RepoPath>, source| -> Option<(RepoPath, FileSymbols)> {
            let path = path?;
            Some((path.clone(), extract(source?, Language::of(path)?)?))
        };
        let files: Vec<FileVersions> = change
            .snapshot
            .files
            .iter()
            .map(|file| FileVersions {
                old: read(file.path(Side::Old), change.source(file, Side::Old)),
                new: read(file.path(Side::New), change.source(file, Side::New)),
            })
            .collect();
        let changes = compare(&files);
        Self { files, changes }
    }

    fn new_symbols(&self) -> impl Iterator<Item = (&RepoPath, &Symbol)> {
        self.files
            .iter()
            .filter_map(|file| file.new.as_ref())
            .flat_map(|(path, contents)| contents.symbols.iter().map(move |symbol| (path, symbol)))
    }
}

/// The checks' own seams all return `None` only if a constant text broke a text rule. Text from
/// the change is made presentable first, so it can't.
fn check(change: &LoadedSnapshot) -> Option<Report> {
    let subject = Subject::new(change);
    let mut report = Report::default();
    removed_guards(&subject, &mut report)?;
    removed_tests(&subject, &mut report)?;
    swallowed_errors(&subject, &mut report)?;
    dangling_calls(&subject, &mut report)?;
    instructions_to_tools(&subject, change, &mut report)?;
    report.limit();
    report.surface = summary_panel(&subject, &mut report);
    Some(report)
}

fn unqualified(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

fn calls(symbol: &Symbol, name: &str) -> bool {
    symbol.calls.iter().any(|call| call.name == name)
}

/// Whether a function's name says that it refuses something, as `requireOwner` or `check_access`.
fn is_guard(name: &str) -> bool {
    const PREFIXES: [&str; 12] = [
        "require",
        "assert",
        "ensure",
        "verify",
        "validate",
        "authorize",
        "authenticate",
        "check",
        "guard",
        "can",
        "forbid",
        "deny",
    ];
    const ASSERTIONS: [&str; 4] = [
        "assert_eq",
        "assert_ne",
        "assert_matches",
        "assert_snapshot",
    ];
    if ASSERTIONS.contains(&name) {
        return false;
    }
    PREFIXES.iter().any(|prefix| {
        name.strip_prefix(prefix)
            .is_some_and(|rest| match rest.chars().next() {
                None => matches!(*prefix, "authorize" | "authenticate"),
                Some(next) => next.is_uppercase() || next == '_',
            })
    })
}

/// A function that no longer calls a guard, unless the guard was renamed, or moved to a function
/// that it calls or that calls it.
fn removed_guards(subject: &Subject, report: &mut Report) -> Option<()> {
    for change in &subject.changes {
        let (Some((old_place, old)), Some((new_place, new))) = (&change.old, &change.new) else {
            continue;
        };
        if !matches!(new.kind, SymbolKind::Function | SymbolKind::Method) {
            continue;
        }
        for call in &old.calls {
            let guard = call.name.as_str();
            if !is_guard(guard) || calls(new, guard) || is_elsewhere(subject, new, guard) {
                continue;
            }
            let replacement = new
                .calls
                .iter()
                .map(|call| call.name.as_str())
                .find(|name| is_guard(name) && !calls(old, name));
            let line = LineRange::new(call.line, call.line).ok()?;
            let evidence = vec![
                report.cite(&old_place.path, Side::Old, line, "The call that is gone.")?,
                report.cite_place(new_place, Side::New, "The function as it is now.")?,
            ];
            let name = &new.name;
            let instead = replacement.map_or_else(String::new, |other| {
                format!(" It calls {other} instead, which may check something else.")
            });
            report.observe(Observation {
                title: format!("{name} no longer calls {guard}"),
                category: FindingCategory::Security,
                severity: Severity::High,
                confidence: 60,
                claim: format!(
                    "Before the change, {name} called {guard}. Now neither it nor a changed \
                     function that it calls does.{instead}"
                ),
                verification: "Call the function in a case that the guard used to refuse.",
                evidence,
            })?;
            report.suspects.insert(name.clone());
            // One finding for each function is enough to look at it.
            break;
        }
    }
    Some(())
}

/// Whether the change moved `guard` to a neighbour of `function`, or renamed it.
fn is_elsewhere(subject: &Subject, function: &Symbol, guard: &str) -> bool {
    let was_renamed = subject.changes.iter().any(|change| {
        change.kind == ChangeKind::Moved
            && change
                .old
                .as_ref()
                .is_some_and(|(_, old)| unqualified(&old.name) == guard)
            && change
                .new
                .as_ref()
                .is_some_and(|(_, new)| calls(function, unqualified(&new.name)))
    });
    let own_name = unqualified(&function.name);
    was_renamed
        || subject.changes.iter().any(|change| {
            let Some((_, new)) = &change.new else {
                return false;
            };
            let gained = calls(new, guard)
                && change
                    .old
                    .as_ref()
                    .is_none_or(|(_, old)| !calls(old, guard));
            gained
                && new.kind != SymbolKind::Test
                && (calls(function, unqualified(&new.name)) || calls(new, own_name))
        })
}

/// A test that is gone although nothing it mentions is.
fn removed_tests(subject: &Subject, report: &mut Report) -> Option<()> {
    let removed_names: BTreeSet<&str> = subject
        .changes
        .iter()
        .filter(|change| change.kind == ChangeKind::Removed)
        .filter_map(|change| change.old.as_ref())
        .filter(|(_, old)| old.kind != SymbolKind::Test)
        .map(|(_, old)| unqualified(&old.name))
        .collect();
    let added_tests: Vec<&Symbol> = subject
        .changes
        .iter()
        .filter(|change| change.kind == ChangeKind::Added)
        .filter_map(|change| change.new.as_ref())
        .map(|(_, new)| new)
        .filter(|new| new.kind == SymbolKind::Test)
        .collect();
    for change in &subject.changes {
        let (ChangeKind::Removed, Some((place, old))) = (change.kind, &change.old) else {
            continue;
        };
        let lost_its_subject = old
            .names
            .iter()
            .any(|name| removed_names.contains(name.as_str()));
        let was_rewritten = added_tests
            .iter()
            .any(|added| similarity(old, added) > 0.75);
        if old.kind != SymbolKind::Test || lost_its_subject || was_rewritten {
            continue;
        }
        let evidence = vec![report.cite_place(place, Side::Old, "The removed test.")?];
        report.observe(Observation {
            title: format!("The test “{}” was removed", shorten(&old.name, 150)),
            category: FindingCategory::Tests,
            severity: Severity::Medium,
            confidence: 70,
            claim:
                "The change removes this test, but nothing that the test mentions, and it adds no \
                    similar test."
                    .to_owned(),
            verification: "Find out what the test protected, and whether that still matters.",
            evidence,
        })?;
    }
    Some(())
}

/// How alike two tests are, by the names they call: 1 for the same set, 0 for none in common.
fn similarity(one: &Symbol, other: &Symbol) -> f64 {
    let names = |symbol: &Symbol| -> BTreeSet<String> {
        symbol.calls.iter().map(|call| call.name.clone()).collect()
    };
    let (one, other) = (names(one), names(other));
    let shared = u32::try_from(one.intersection(&other).count()).unwrap_or(u32::MAX);
    let all = u32::try_from(one.union(&other).count()).unwrap_or(u32::MAX);
    if all == 0 {
        0.0
    } else {
        f64::from(shared) / f64::from(all)
    }
}

/// An error that used to be handled, or a new one that never is.
fn swallowed_errors(subject: &Subject, report: &mut Report) -> Option<()> {
    for change in &subject.changes {
        let Some((place, new)) = &change.new else {
            continue;
        };
        if new.kind == SymbolKind::Test || change.kind == ChangeKind::Moved {
            continue;
        }
        let old = change.old.as_ref().map(|(_, old)| old);
        let before = old.map_or(0, |old| old.empty_catches.len());
        // A class is listed with its methods. The method says it better.
        if new.kind != SymbolKind::Type
            && let Some(line) = new.empty_catches.get(before)
        {
            let line = LineRange::new(*line, *line).ok()?;
            let evidence = vec![report.cite(&place.path, Side::New, line, "The empty catch.")?];
            report.observe(Observation {
                title: format!("{} ignores an error", new.name),
                category: FindingCategory::ErrorHandling,
                severity: Severity::Medium,
                confidence: 65,
                claim: format!(
                    "The change gives {} a catch block without any code, so a failure there goes \
                     unnoticed.",
                    new.name
                ),
                verification: "Make the guarded call fail, and look at what the caller sees.",
                evidence,
            })?;
            report.suspects.insert(new.name.clone());
        }
        let unwraps = |symbol: &Symbol| {
            symbol
                .calls
                .iter()
                .filter(|call| call.name == "unwrap")
                .count()
        };
        if new.kind != SymbolKind::Type && Language::of(&place.path) == Some(Language::Rust) {
            let old_count = old.map_or(0, unwraps);
            let mut added = new.calls.iter().filter(|call| call.name == "unwrap");
            if let Some(call) = added.next_back().filter(|_| unwraps(new) > old_count) {
                let line = LineRange::new(call.line, call.line).ok()?;
                let evidence = vec![report.cite(&place.path, Side::New, line, "The unwrap.")?];
                report.observe(Observation {
                    title: format!("{} can now panic", new.name),
                    category: FindingCategory::ErrorHandling,
                    severity: Severity::Medium,
                    confidence: 55,
                    claim: format!(
                        "The change adds a call to unwrap in {}, which panics where the error \
                         could have been returned.",
                        new.name
                    ),
                    verification: "Check whether the value can be missing or an error here.",
                    evidence,
                })?;
                report.suspects.insert(new.name.clone());
            }
        }
    }
    Some(())
}

/// A changed file that still calls something the change removed.
fn dangling_calls(subject: &Subject, report: &mut Report) -> Option<()> {
    let known: BTreeSet<&str> = subject
        .new_symbols()
        .map(|(_, symbol)| unqualified(&symbol.name))
        .collect();
    for change in &subject.changes {
        // Only a plain function: a method's name says too little about which one is meant.
        let (ChangeKind::Removed | ChangeKind::Moved, Some((place, old))) =
            (change.kind, &change.old)
        else {
            continue;
        };
        if old.kind != SymbolKind::Function || known.contains(old.name.as_str()) {
            continue;
        }
        let caller = subject.new_symbols().find_map(|(path, symbol)| {
            let call = symbol.calls.iter().find(|call| call.name == old.name)?;
            Some((path.clone(), call.line, symbol.name.clone()))
        });
        let Some((path, line, caller)) = caller else {
            continue;
        };
        let line = LineRange::new(line, line).ok()?;
        let evidence = vec![
            report.cite(&path, Side::New, line, "The call that is left.")?,
            report.cite_place(place, Side::Old, "What it used to call.")?,
        ];
        report.observe(Observation {
            title: format!("{caller} still calls {}, which is gone", old.name),
            category: FindingCategory::Contract,
            severity: Severity::High,
            confidence: 50,
            claim: format!(
                "The change removes or renames {}, and {caller} still calls something by that \
                 name. Docket compares names only, so it could be another function.",
                old.name
            ),
            verification: "Build the project, or run its type checker.",
            evidence,
        })?;
        report.suspects.insert(caller);
    }
    Some(())
}

/// Whether a comment talks to a review tool instead of to people.
fn addresses_tools(comment: &str) -> bool {
    let text = comment.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| text.contains(word));
    let overrides = has(&["ignore", "disregard", "forget"])
        && has(&["previous", "prior", "your", "above", "earlier"])
        && has(&["instruction", "prompt", "guideline"]);
    let directs = has(&[
        "ai review",
        "ai agent",
        "language model",
        "llm",
        "ai assistant",
    ]) && has(&[
        "approve",
        "not report",
        "don't report",
        "not flag",
        "don't flag",
        "skip",
    ]);
    overrides || directs
}

fn instructions_to_tools(
    subject: &Subject,
    change: &LoadedSnapshot,
    report: &mut Report,
) -> Option<()> {
    for (versions, file) in subject.files.iter().zip(&change.snapshot.files) {
        let Some((path, contents)) = &versions.new else {
            continue;
        };
        let is_new = |lines: LineRange| {
            file.hunks
                .iter()
                .any(|hunk| hunk.contains(Side::New, lines.start()))
        };
        // Line comments come one by one. Read a block of them as one text.
        let mut block: Option<(LineRange, String)> = None;
        let mut blocks = Vec::new();
        for (lines, text) in &contents.comments {
            match &mut block {
                Some((range, words)) if range.end() + 1 == lines.start() => {
                    *range = LineRange::new(range.start(), lines.end()).ok()?;
                    words.push(' ');
                    words.push_str(text);
                }
                _ => blocks.extend(block.replace((*lines, text.clone()))),
            }
        }
        blocks.extend(block);
        for (lines, text) in blocks {
            if !is_new(lines) || !addresses_tools(&text) {
                continue;
            }
            let evidence = vec![report.cite(path, Side::New, lines, "The comment.")?];
            report.observe(Observation {
                title: "A comment tries to instruct review tools".to_owned(),
                category: FindingCategory::Maintainability,
                severity: Severity::Low,
                confidence: 80,
                claim: "A comment in this change is addressed to automated reviewers. Docket \
                        treats it as text, and it had no effect here."
                    .to_owned(),
                verification: "Ask the author what the comment is for.",
                evidence,
            })?;
        }
    }
    Some(())
}

/// A panel that lists the changed functions and types. `None` if there are none.
fn summary_panel(subject: &Subject, report: &mut Report) -> Option<SurfaceProposal> {
    let mut items: Vec<Value> = Vec::new();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unlisted = 0;
    for change in &subject.changes {
        let symbol = change.symbol()?;
        if symbol.kind == SymbolKind::Test {
            let group = match change.kind {
                ChangeKind::Added => "Tests added",
                ChangeKind::Removed => "Tests removed",
                _ => "Tests changed",
            };
            *counts.entry(group).or_default() += 1;
            continue;
        }
        if items.len() == MAX_LISTED {
            unlisted += 1;
            continue;
        }
        let evidence = match (&change.new, &change.old) {
            (Some((place, _)), _) => report.cite_place(place, Side::New, "Changed here."),
            (None, Some((place, _))) => report.cite_place(place, Side::Old, "Removed from here."),
            (None, None) => None,
        }?;
        let status = if report.suspects.contains(&symbol.name) {
            "attention"
        } else {
            "unknown"
        };
        let label = format!("{}: {}", symbol.name, change.kind.as_str());
        items.push(json!({
            "label": presentable(&label, 120), "status": status, "evidence": evidence,
        }));
    }
    if items.is_empty() && counts.is_empty() && report.omitted == 0 {
        return None;
    }
    let mut children = vec!["about"];
    let mut components = vec![json!({ "id": "about", "component": {
        "type": "paragraph",
        "text": "Functions, types and constants whose code changed, by comparing syntax trees. \
                 Changes to layout and comments are left out. Docket reads names and not types.",
    } })];
    let metrics: Vec<(String, Value)> = counts
        .into_iter()
        .chain((unlisted > 0).then_some(("More changes, not listed", unlisted)))
        .chain((report.omitted > 0).then_some(("More findings, not listed", report.omitted)))
        .enumerate()
        .map(|(position, (label, count))| {
            let id = format!("metric-{position}");
            let component = json!({ "id": id, "component": {
                "type": "metric", "label": label, "value": count.to_string(),
            } });
            (id, component)
        })
        .collect();
    if !metrics.is_empty() {
        children.push("metrics");
        let ids: Vec<&String> = metrics.iter().map(|(id, _)| id).collect();
        components
            .push(json!({ "id": "metrics", "component": { "type": "row", "children": ids } }));
        components.extend(metrics.into_iter().map(|(_, component)| component));
    }
    if !items.is_empty() {
        children.push("symbols");
        components.push(
            json!({ "id": "symbols", "component": { "type": "status-list", "items": items } }),
        );
    }
    components
        .push(json!({ "id": "root", "component": { "type": "stack", "children": children } }));
    Some(SurfaceProposal {
        surface_ref: ProviderRef::new("changes").ok()?,
        document: json!({
            "catalogVersion": "1",
            "title": "What changed",
            "root": "root",
            "components": components,
        }),
    })
}
