//! What a screen shows, as plain data. All repository and provider text passes through
//! [`shown`] here, so no renderer has to remember to.

use std::collections::{BTreeMap, BTreeSet};

use docket_domain::anchor::{AnchorPrecision, CodeAnchor, LineRange, Side};
use docket_domain::decision::{DecisionAction, Disposition};
use docket_domain::evidence::{Evidence, EvidenceKind, Provenance};
use docket_domain::finding::{Finding, Severity, Support};
use docket_domain::id::{EvidenceId, FindingId, ProviderRef, ReviewId};
use docket_domain::path::RepoPath;
use docket_domain::protocol::Stage;
use docket_domain::review::{ReviewEvent, ReviewStatus};
use docket_domain::run::{AnalysisRun, RunStatus};
use docket_domain::snapshot::{ChangedFile, FileStatus};
use docket_domain::text::reveal_hidden_characters;
use docket_store::{RunRecord, SurfaceContent};
use docket_surfaces::{Action, Component, CoverageStatus, ItemStatus, SurfaceDocument};

use crate::breakdown::{Breakdown, Reading, Section};
use crate::model::{Command, Model, ReviewTab, ReviewView};
use crate::open_review::{OpenReview, Sources};

/// The whole window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    Inbox(InboxScreen),
    Review(Box<ReviewScreen>),
}

/// A problem, with a reference that also appears in the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub message: String,
    pub reference: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboxScreen {
    pub reviews: Vec<InboxRow>,
    /// Reviews that can't be read.
    pub damaged: usize,
    /// The title of the review that is about to be deleted, if the reviewer confirms.
    pub deleting: Option<String>,
    pub notice: Option<Notice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboxRow {
    pub id: ReviewId,
    pub title: String,
    pub repository: String,
    pub status: &'static str,
    pub detail: String,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewScreen {
    pub title: String,
    pub breadcrumb: String,
    pub status: &'static str,
    pub view: ReviewView,
    pub breakdown: BreakdownView,
    pub files: Vec<FileRow>,
    pub tab: ReviewTab,
    pub findings: Vec<FindingRow>,
    pub finding: Option<FindingCard>,
    pub panel: PanelView,
    pub summary: Vec<String>,
    pub activity: Vec<ActivityRow>,
    pub progress: Option<ProgressView>,
    /// Why the latest run has no results, or why the review needs attention.
    pub warnings: Vec<String>,
    pub comment: Option<CommentPreview>,
    pub notice: Option<Notice>,
    /// What can be done with the review now, in order.
    pub actions: Vec<(&'static str, Command)>,
    /// How the selected finding can be judged now. Empty when it can't be.
    pub judgements: Vec<(&'static str, Command)>,
}

/// What the change does, item by item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BreakdownView {
    /// It is still being read.
    Reading,
    /// It can't be made. The findings and decisions are still there.
    Impossible,
    Ready {
        /// The sections that have items.
        sections: Vec<(Section, Vec<BreakdownRow>)>,
        /// How many items are only in the diff.
        hidden: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BreakdownRow {
    /// For [`Command::OpenItem`].
    pub position: usize,
    pub name: String,
    pub what: String,
    pub effects: Vec<String>,
    pub location: String,
    /// What was found there.
    pub findings: Vec<FindingRow>,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRow {
    pub path: String,
    /// A word for what happened to the file.
    pub change: &'static str,
    pub counts: String,
    /// How many findings cite the file.
    pub findings: usize,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindingRow {
    pub id: FindingId,
    pub title: String,
    pub severity: Severity,
    pub support: Support,
    pub disposition: Disposition,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindingCard {
    pub row: FindingRow,
    pub category: &'static str,
    pub confidence: String,
    pub support_text: &'static str,
    pub claim: String,
    pub hypothesis: Option<String>,
    pub suggested_verification: Option<String>,
    pub evidence: Vec<EvidenceCard>,
    pub source: String,
    /// The reviewer's decisions and notes, oldest first.
    pub history: Vec<String>,
    /// The finding reads differently from when it was last judged.
    pub changed_since_decision: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidenceCard {
    pub id: EvidenceId,
    pub location: String,
    pub kind: &'static str,
    pub match_text: &'static str,
    pub exact: bool,
    pub note: Option<String>,
    /// The cited lines, unless the source is gone.
    pub excerpt: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityRow {
    pub event: &'static str,
    pub subject: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressView {
    pub text: String,
    pub findings: usize,
}

/// The comment Docket would propose. There is no way to send it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentPreview {
    pub target: String,
    pub body: String,
}

/// The generated view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PanelView {
    /// The run proposed none.
    None,
    Accepted {
        title: String,
        /// Who composed it.
        source: String,
        content: SurfaceView,
    },
    /// It was refused. The findings and the diff are the fallback.
    Rejected { reason: String },
}

/// A panel's components, resolved against Docket's own records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SurfaceView {
    Heading(String),
    Paragraph(String),
    Reference(Link),
    Badge {
        text: &'static str,
        exact: bool,
    },
    Metric {
        label: String,
        value: String,
    },
    Stack(Vec<Self>),
    Row(Vec<Self>),
    Section {
        title: String,
        children: Vec<Self>,
    },
    /// Shown one below the other, under their labels.
    Tabs(Vec<(String, Self)>),
    Findings(Vec<FindingRow>),
    Excerpt {
        location: String,
        text: Option<String>,
    },
    StatusList(Vec<(String, ItemStatus, Option<Link>)>),
    TestMatrix {
        columns: Vec<String>,
        rows: Vec<MatrixRowView>,
    },
    Action {
        label: String,
        command: Command,
    },
}

/// One row of a test matrix, with a cell for each column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatrixRowView {
    pub label: String,
    pub cells: Vec<(CoverageStatus, Option<Link>)>,
}

/// A link to evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub text: String,
    pub evidence: EvidenceId,
}

/// Untrusted text, with nothing in it hidden.
pub(crate) fn shown(text: impl AsRef<str>) -> String {
    reveal_hidden_characters(text.as_ref()).into_owned()
}

fn location(anchor: &CodeAnchor) -> String {
    lines_of(&anchor.path, anchor.side, anchor.lines)
}

fn lines_of(path: &RepoPath, side: Side, lines: LineRange) -> String {
    let range = if lines.line_count() == 1 {
        lines.start().to_string()
    } else {
        format!("{}–{}", lines.start(), lines.end())
    };
    let side = match side {
        Side::Old => "before",
        Side::New => "after",
    };
    format!("{}:{range} ({side})", shown(path.as_str()))
}

pub(crate) const fn status_label(status: ReviewStatus) -> &'static str {
    match status {
        ReviewStatus::Draft => "Draft",
        ReviewStatus::InputsLocked => "New",
        ReviewStatus::Analyzing => "Analyzing",
        ReviewStatus::ReadyForReview => "Ready for review",
        ReviewStatus::Reviewing => "Reviewing",
        ReviewStatus::Complete => "Completed",
        ReviewStatus::Failed => "Analysis failed",
        ReviewStatus::Cancelled => "Analysis cancelled",
        ReviewStatus::Stale => "Outdated",
        ReviewStatus::NeedsRebase => "Needs rebase",
    }
}

const fn change_label(file: &ChangedFile) -> &'static str {
    match file.status {
        _ if file.binary => "binary",
        FileStatus::Added => "added",
        FileStatus::Deleted => "deleted",
        FileStatus::Renamed => "renamed",
        FileStatus::Copied => "copied",
        FileStatus::TypeChanged => "type changed",
        FileStatus::Modified if file.whitespace_only => "whitespace only",
        FileStatus::Modified => "modified",
    }
}

/// How many findings cite each file, by its position in the snapshot. A provider decides how
/// many findings there are, so this looks everything up once instead of once for each file.
fn findings_by_file(open: &OpenReview) -> BTreeMap<usize, usize> {
    let mut counts = BTreeMap::new();
    let Some(run) = open.shown_run() else {
        return counts;
    };
    let positions: BTreeMap<(Side, &RepoPath), usize> = open
        .snapshot
        .files
        .iter()
        .enumerate()
        .flat_map(|(position, file)| {
            [Side::Old, Side::New]
                .into_iter()
                .filter_map(move |side| Some(((side, file.path(side)?), position)))
        })
        .collect();
    let cited: BTreeMap<&EvidenceId, usize> = run
        .evidence
        .iter()
        .filter_map(|evidence| {
            let anchor = &evidence.anchor;
            Some((&evidence.id, *positions.get(&(anchor.side, &anchor.path))?))
        })
        .collect();
    for finding in &run.findings {
        let files: BTreeSet<usize> = finding
            .evidence_ids
            .iter()
            .filter_map(|id| cited.get(id).copied())
            .collect();
        for file in files {
            *counts.entry(file).or_default() += 1;
        }
    }
    counts
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

impl Model {
    /// What to draw now.
    pub fn screen(&self) -> Screen {
        self.workspace.current().map_or_else(
            || Screen::Inbox(self.inbox_screen()),
            |open| Screen::Review(Box::new(self.review_screen(open))),
        )
    }

    fn inbox_screen(&self) -> InboxScreen {
        let row = |(position, summary): (usize, &docket_store::ReviewSummary)| InboxRow {
            id: summary.review.id.clone(),
            title: shown(summary.review.title.as_str()),
            repository: shown(&summary.repository_name),
            status: status_label(summary.review.status),
            detail: format!(
                "{} · {}",
                plural(summary.changed_files, "file", "files"),
                match summary.undecided_findings.len() {
                    0 => "nothing undecided".to_owned(),
                    count => format!("{count} undecided"),
                }
            ),
            selected: position == self.inbox_selection,
        };
        InboxScreen {
            reviews: self.reviews.iter().enumerate().map(row).collect(),
            damaged: self.damaged_reviews,
            deleting: self
                .reviews
                .iter()
                .find(|summary| Some(&summary.review.id) == self.deleting.as_ref())
                .map(|summary| shown(summary.review.title.as_str())),
            notice: self.notice.clone(),
        }
    }

    fn review_screen(&self, open: &OpenReview) -> ReviewScreen {
        let status = open.review.status;
        let run = open.shown_run();
        let findings: Vec<FindingRow> = run
            .iter()
            .flat_map(|record| &record.findings)
            .map(|finding| self.finding_row(open, finding))
            .collect();
        let selected = self
            .selected_finding
            .as_ref()
            .and_then(|id| open.finding(id));
        ReviewScreen {
            title: shown(open.review.title.as_str()),
            breadcrumb: format!(
                "{} · {} {} → {} {}",
                shown(open.snapshot.repository.display_name.as_str()),
                shown(&open.review.target_ref),
                open.snapshot.base.short(),
                shown(&open.review.head_ref),
                open.snapshot.head.short(),
            ),
            status: status_label(status),
            view: self.view,
            breakdown: match &open.reading {
                Reading::Underway(_) => BreakdownView::Reading,
                Reading::Impossible => BreakdownView::Impossible,
                Reading::Done(breakdown) => self.breakdown(open, breakdown),
            },
            files: self.file_rows(open),
            tab: self.tab,
            findings,
            finding: selected.map(|finding| self.finding_card(open, finding)),
            panel: run.map_or(PanelView::None, |record| self.panel(open, record)),
            summary: summary(open, run),
            activity: open
                .audit
                .iter()
                .rev()
                .map(|audit| ActivityRow {
                    event: audit.kind.as_str(),
                    subject: audit.subject.as_deref().map(shown),
                })
                .collect(),
            progress: open.active.as_ref().map(|active| ProgressView {
                text: active.progress.as_ref().map_or_else(
                    || "Starting the analysis".to_owned(),
                    |progress| {
                        match progress.stage {
                            Stage::ReadingDiff => "Reading the diff",
                            Stage::CollectingEvidence => "Collecting evidence",
                            Stage::Reviewing => "Reviewing",
                            Stage::ComposingSurface => "Composing the panel",
                        }
                        .to_owned()
                    },
                ),
                findings: active.record.findings.len(),
            }),
            warnings: warnings(open),
            comment: selected
                .filter(|_| self.comment_open)
                .map(|finding| comment(open, finding)),
            notice: self.notice.clone(),
            actions: actions(open),
            judgements: judgements(open, selected),
        }
    }

    fn breakdown(&self, open: &OpenReview, breakdown: &Breakdown) -> BreakdownView {
        let mut found: BTreeMap<usize, Vec<FindingRow>> = BTreeMap::new();
        for finding in open.shown_run().into_iter().flat_map(|run| &run.findings) {
            if let Some(position) = open.item_of(finding) {
                let row = self.finding_row(open, finding);
                found.entry(position).or_default().push(row);
            }
        }
        let mut sections: Vec<(Section, Vec<BreakdownRow>)> = Vec::new();
        for (position, item) in breakdown.items.iter().enumerate() {
            let row = BreakdownRow {
                position,
                name: shown(&item.name),
                what: shown(&item.what),
                effects: item.effects.iter().map(shown).collect(),
                location: item
                    .target()
                    .map_or_else(String::new, |target| match target.lines {
                        Some(lines) => lines_of(&target.path, target.side, lines),
                        None => shown(target.path.as_str()),
                    }),
                findings: found.remove(&position).unwrap_or_default(),
                selected: self.selected_item == Some(position),
            };
            match sections.last_mut() {
                Some((section, rows)) if *section == item.section => rows.push(row),
                _ => sections.push((item.section, vec![row])),
            }
        }
        BreakdownView::Ready {
            sections,
            hidden: breakdown.hidden,
        }
    }

    fn file_rows(&self, open: &OpenReview) -> Vec<FileRow> {
        let cited = findings_by_file(open);
        open.snapshot
            .files
            .iter()
            .enumerate()
            .map(|(position, file)| FileRow {
                path: shown(file.display_path()),
                change: change_label(file),
                counts: format!("+{} −{}", file.additions, file.deletions),
                findings: cited.get(&position).copied().unwrap_or_default(),
                selected: self
                    .target
                    .as_ref()
                    .is_some_and(|target| file.path(target.side) == Some(&target.path)),
            })
            .collect()
    }

    fn finding_row(&self, open: &OpenReview, finding: &Finding) -> FindingRow {
        FindingRow {
            id: finding.id.clone(),
            title: shown(finding.title.as_str()),
            severity: finding.severity,
            support: finding.support,
            disposition: open.disposition(&finding.id),
            selected: self.selected_finding.as_ref() == Some(&finding.id),
        }
    }

    fn finding_card(&self, open: &OpenReview, finding: &Finding) -> FindingCard {
        let last_judged = open
            .decisions_on(&finding.id)
            .rfind(|decision| matches!(decision.action, DecisionAction::SetDisposition(_)));
        FindingCard {
            row: self.finding_row(open, finding),
            category: finding.category.as_str(),
            confidence: format!(
                "{}% by the provider's own estimate",
                finding.confidence.get()
            ),
            support_text: match finding.support {
                Support::Linked => "Cites code in this change. The claim itself is unverified.",
                Support::Approximate => {
                    "Cites code, but not word for word. Check the lines yourself."
                }
                Support::Unsupported => "Unsupported suggestion: it cites nothing in this change.",
            },
            claim: shown(finding.claim.as_str()),
            hypothesis: finding.hypothesis.as_ref().map(|text| shown(text.as_str())),
            suggested_verification: finding
                .suggested_verification
                .as_ref()
                .map(|text| shown(text.as_str())),
            evidence: finding
                .evidence_ids
                .iter()
                .filter_map(|id| open.evidence(id))
                .map(|evidence| evidence_card(open, evidence))
                .collect(),
            source: open
                .shown_run()
                .map_or_else(String::new, |record| source(&record.run)),
            history: open
                .decisions_on(&finding.id)
                .map(|decision| {
                    let action = match decision.action {
                        DecisionAction::SetDisposition(disposition) => {
                            format!("Marked {}", disposition.as_str())
                        }
                        DecisionAction::AddNote => "Note".to_owned(),
                    };
                    match &decision.rationale {
                        Some(rationale) => format!("{action}: {}", shown(rationale.as_str())),
                        None => action,
                    }
                })
                .collect(),
            changed_since_decision: last_judged
                .is_some_and(|decision| decision.finding_revision != finding.revision()),
        }
    }

    fn panel(&self, open: &OpenReview, record: &RunRecord) -> PanelView {
        // The latest panel wins. More than one is unusual.
        match record.surfaces.last().map(|surface| &surface.content) {
            None => PanelView::None,
            Some(SurfaceContent::Rejected { reason }) => PanelView::Rejected {
                reason: shown(reason),
            },
            Some(SurfaceContent::Accepted { document }) => {
                match self.surface(open, document, &document.root) {
                    Some(content) => PanelView::Accepted {
                        title: shown(document.title.as_str()),
                        source: source(&record.run),
                        content,
                    },
                    None => PanelView::Rejected {
                        reason: "the stored panel is damaged".to_owned(),
                    },
                }
            }
        }
    }

    /// Resolves one component. `None` means the document refers to something that isn't there,
    /// which validation rules out for a document that wasn't tampered with.
    fn surface(
        &self,
        open: &OpenReview,
        document: &SurfaceDocument<EvidenceId, FindingId>,
        id: &ProviderRef,
    ) -> Option<SurfaceView> {
        let children = |ids: &[ProviderRef]| -> Option<Vec<SurfaceView>> {
            ids.iter()
                .map(|id| self.surface(open, document, id))
                .collect()
        };
        let link = |id: &EvidenceId| -> Option<Link> {
            Some(Link {
                text: location(&open.evidence(id)?.anchor),
                evidence: id.clone(),
            })
        };
        let text = |label: &docket_surfaces::Label| shown(label.as_str());
        Some(match document.component(id)? {
            Component::Heading { text: heading } => SurfaceView::Heading(text(heading)),
            Component::Paragraph { text } => SurfaceView::Paragraph(shown(text.as_str())),
            Component::CodeReference { evidence } => SurfaceView::Reference(link(evidence)?),
            Component::EvidenceBadge { evidence } => {
                let precision = open.evidence(evidence)?.anchor.precision;
                SurfaceView::Badge {
                    text: match_text(precision),
                    exact: precision == AnchorPrecision::Exact,
                }
            }
            Component::Metric { label, value } => SurfaceView::Metric {
                label: text(label),
                value: text(value),
            },
            Component::Stack { children: ids } => SurfaceView::Stack(children(ids)?),
            Component::Row { children: ids } => SurfaceView::Row(children(ids)?),
            Component::Section {
                title,
                children: ids,
            } => SurfaceView::Section {
                title: text(title),
                children: children(ids)?,
            },
            Component::Tabs { tabs } => SurfaceView::Tabs(
                tabs.iter()
                    .map(|tab| Some((text(&tab.label), self.surface(open, document, &tab.child)?)))
                    .collect::<Option<_>>()?,
            ),
            Component::FindingList { findings } => SurfaceView::Findings(
                findings
                    .iter()
                    .map(|id| Some(self.finding_row(open, open.finding(id)?)))
                    .collect::<Option<_>>()?,
            ),
            Component::DiffExcerpt { evidence } => {
                let evidence = open.evidence(evidence)?;
                SurfaceView::Excerpt {
                    location: location(&evidence.anchor),
                    text: open.excerpt(evidence).map(shown),
                }
            }
            Component::StatusList { items } => SurfaceView::StatusList(
                items
                    .iter()
                    .map(|item| {
                        let link = item.evidence.as_ref().and_then(link);
                        (text(&item.label), item.status, link)
                    })
                    .collect(),
            ),
            Component::TestMatrix { columns, rows } => SurfaceView::TestMatrix {
                columns: columns.iter().map(text).collect(),
                rows: rows
                    .iter()
                    .map(|row| {
                        let cells = row
                            .cells
                            .iter()
                            .map(|cell| (cell.status, cell.evidence.as_ref().and_then(link)))
                            .collect();
                        MatrixRowView {
                            label: text(&row.label),
                            cells,
                        }
                    })
                    .collect(),
            },
            Component::Action { label, action } => SurfaceView::Action {
                label: text(label),
                command: match action {
                    Action::NavigateToEvidence { evidence } => {
                        Command::GoToEvidence(evidence.clone())
                    }
                    Action::OpenFinding { finding } => Command::SelectFinding(finding.clone()),
                },
            },
        })
    }
}

fn actions(open: &OpenReview) -> Vec<(&'static str, Command)> {
    let status = open.review.status;
    let mut actions = Vec::new();
    if matches!(status, ReviewStatus::Stale | ReviewStatus::NeedsRebase) {
        actions.push(("Load new version", Command::LoadNewVersion));
    }
    if open.active.is_some() {
        actions.push(("Cancel analysis", Command::CancelAnalysis));
    } else if status.allows(ReviewEvent::AnalysisStarted)
        && matches!(open.sources, Sources::Loaded(_))
    {
        let label = if open.runs.is_empty() {
            "Analyze"
        } else {
            "Analyze again"
        };
        actions.push((label, Command::StartAnalysis));
    }
    if status.allows(ReviewEvent::Completed) {
        actions.push(("Complete review", Command::CompleteReview));
    }
    if status.allows(ReviewEvent::Reopened) {
        actions.push(("Reopen", Command::ReopenReview));
    }
    actions
}

fn judgements(open: &OpenReview, finding: Option<&Finding>) -> Vec<(&'static str, Command)> {
    let Some(finding) = finding else {
        return Vec::new();
    };
    if !open.review.status.allows(ReviewEvent::DecisionRecorded) {
        return Vec::new();
    }
    let current = open.disposition(&finding.id);
    [
        ("Accept", Disposition::Accepted),
        ("Reject", Disposition::Rejected),
        ("Investigate", Disposition::NeedsInvestigation),
        ("Undo", Disposition::Undecided),
    ]
    .into_iter()
    .filter(|(_, disposition)| *disposition != current)
    .map(|(label, disposition)| (label, Command::Decide(disposition)))
    .collect()
}

const fn match_text(precision: AnchorPrecision) -> &'static str {
    match precision {
        AnchorPrecision::Exact => "Matches the source",
        AnchorPrecision::Approximate => "Approximate: the source reads differently",
    }
}

fn evidence_card(open: &OpenReview, evidence: &Evidence) -> EvidenceCard {
    EvidenceCard {
        id: evidence.id.clone(),
        location: location(&evidence.anchor),
        kind: match (evidence.kind, &evidence.provenance) {
            (EvidenceKind::Diff, _) => "Changed code",
            (EvidenceKind::Source, _) => "Unchanged code",
            (EvidenceKind::StaticAnalysis, Provenance::Docket { .. }) => "Found by Docket",
            (EvidenceKind::Test, _) => "Test run",
            (EvidenceKind::HumanNote, _) => "Reviewer's note",
            (EvidenceKind::StaticAnalysis, _) => "Tool output",
        },
        match_text: match_text(evidence.anchor.precision),
        exact: evidence.anchor.precision == AnchorPrecision::Exact,
        note: evidence.note.as_ref().map(|note| shown(note.as_str())),
        excerpt: open.excerpt(evidence).map(shown),
    }
}

fn source(run: &AnalysisRun) -> String {
    run.provider.as_ref().map_or_else(
        || "Unknown provider".to_owned(),
        |provider| {
            let model = provider
                .model
                .as_ref()
                .map_or_else(String::new, |model| format!(", {model}"));
            shown(format!(
                "{} {}{model}, prompt {}",
                provider.name, provider.version, provider.prompt_version
            ))
        },
    )
}

fn summary(open: &OpenReview, run: Option<&RunRecord>) -> Vec<String> {
    let files = &open.snapshot.files;
    let count =
        |predicate: fn(&ChangedFile) -> bool| files.iter().filter(|file| predicate(file)).count();
    let mut lines = vec![format!(
        "{}, +{} −{}",
        plural(files.len(), "changed file", "changed files"),
        files
            .iter()
            .map(|file| u64::from(file.additions))
            .sum::<u64>(),
        files
            .iter()
            .map(|file| u64::from(file.deletions))
            .sum::<u64>(),
    )];
    for (number, what) in [
        (
            count(|file| file.whitespace_only),
            "with whitespace changes only",
        ),
        (count(|file| file.binary), "binary, not shown"),
        (count(|file| file.status == FileStatus::Renamed), "renamed"),
        (count(|file| file.status == FileStatus::Deleted), "deleted"),
    ] {
        if number > 0 {
            lines.push(format!("{number} {what}"));
        }
    }
    if let Some(record) = run {
        let unsupported = record
            .findings
            .iter()
            .filter(|finding| finding.support == Support::Unsupported)
            .count();
        lines.push(format!(
            "{} from {}, {unsupported} without evidence",
            plural(record.findings.len(), "finding", "findings"),
            source(&record.run),
        ));
        let gone = open
            .decisions
            .iter()
            .map(|decision| &decision.finding_id)
            .filter(|id| open.finding(id).is_none())
            .collect::<BTreeSet<_>>()
            .len();
        if gone > 0 {
            lines.push(format!(
                "{} you judged earlier no longer reported; the decisions are kept",
                plural(gone, "finding", "findings")
            ));
        }
    }
    lines.push("No test was run. Docket only read the code.".to_owned());
    lines
}

fn warnings(open: &OpenReview) -> Vec<String> {
    let mut warnings = Vec::new();
    match open.review.status {
        ReviewStatus::Stale => warnings.push(
            "The branch has new commits. This is the older version; load the new one to decide."
                .to_owned(),
        ),
        ReviewStatus::NeedsRebase => warnings.push(
            "The branch was rebuilt on another base. Load the new version to go on.".to_owned(),
        ),
        _ => {}
    }
    if open.sources == Sources::Missing {
        warnings.push(
            "The repository or these commits can't be read, so no source is shown.".to_owned(),
        );
    }
    if let Some(record) = open.runs.last() {
        let kept = open
            .shown_run()
            .is_some_and(|shown| shown.run.id != record.run.id);
        let results = if kept {
            " The earlier results are still here."
        } else if record.findings.is_empty() {
            ""
        } else {
            " The findings below are incomplete."
        };
        match &record.run.status {
            RunStatus::Failed { message, .. } => {
                warnings.push(format!("{}{results}", shown(message.as_str())));
            }
            RunStatus::Cancelled => {
                warnings.push(format!("You cancelled the last analysis.{results}"));
            }
            RunStatus::Completed { .. } | RunStatus::Running => {}
        }
    }
    warnings
}

fn comment(open: &OpenReview, finding: &Finding) -> CommentPreview {
    let first = finding
        .evidence_ids
        .first()
        .and_then(|id| open.evidence(id));
    let note = open
        .decisions_on(&finding.id)
        .rev()
        .find_map(|decision| decision.rationale.as_ref());
    let mut body = vec![shown(note.unwrap_or(&finding.claim).as_str())];
    if note.is_none()
        && let Some(verification) = &finding.suggested_verification
    {
        body.push(shown(verification.as_str()));
    }
    CommentPreview {
        target: first.map_or_else(
            || "The whole change (the finding cites no line)".to_owned(),
            |evidence| {
                format!(
                    "{} at {}",
                    location(&evidence.anchor),
                    evidence.anchor.commit.short()
                )
            },
        ),
        body: body.join("\n\n"),
    }
}
