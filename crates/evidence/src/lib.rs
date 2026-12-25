//! Turns what a provider cites into evidence Docket can stand behind: it reads the cited lines
//! from the snapshot itself and pins them to a blob and a digest.

use std::collections::BTreeMap;

use docket_domain::anchor::{AnchorPrecision, AnchorState, CodeAnchor, LineRange, Side};
use docket_domain::digest::ContentDigest;
use docket_domain::evidence::{Evidence, EvidenceKind, Provenance};
use docket_domain::id::EvidenceId;
use docket_domain::path::{ObjectId, RepoPath};
use docket_domain::protocol::EvidenceProposal;
use docket_domain::snapshot::{ChangedFile, ReviewSnapshot};
use docket_domain::source::SourceText;
use docket_domain::time::UnixMillis;

/// The most lines one piece of evidence may cover. "The whole file" is not a citation.
pub const MAX_EVIDENCE_LINES: u32 = 200;

/// Why a citation was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum EvidenceRejection {
    #[error("the change has no such file on that side")]
    UnknownFile,
    #[error("the file is binary or too large to read")]
    UnreadableFile,
    #[error("the file has fewer lines")]
    LinesOutsideFile,
    #[error("the citation covers more than {MAX_EVIDENCE_LINES} lines")]
    TooManyLines,
}

/// The snapshot that citations are checked against.
#[derive(Clone, Copy, Debug)]
pub struct EvidenceSource<'a> {
    pub snapshot: &'a ReviewSnapshot,
    pub texts: &'a BTreeMap<ObjectId, SourceText>,
}

impl<'a> EvidenceSource<'a> {
    fn text(&self, file: &ChangedFile, side: Side) -> Option<&'a SourceText> {
        self.texts.get(file.blob(side)?)
    }

    /// Checks one citation and turns it into evidence.
    pub fn resolve(
        &self,
        proposal: &EvidenceProposal,
        provenance: Provenance,
        now: UnixMillis,
    ) -> Result<Evidence, EvidenceRejection> {
        let EvidenceProposal {
            path, side, lines, ..
        } = proposal;
        let file = self
            .snapshot
            .file(*side, path)
            .ok_or(EvidenceRejection::UnknownFile)?;
        let blob = file.blob(*side).ok_or(EvidenceRejection::UnreadableFile)?;
        let text = self
            .text(file, *side)
            .ok_or(EvidenceRejection::UnreadableFile)?;
        if lines.line_count() > MAX_EVIDENCE_LINES {
            return Err(EvidenceRejection::TooManyLines);
        }
        let excerpt = text
            .excerpt(*lines)
            .ok_or(EvidenceRejection::LinesOutsideFile)?;
        let content_digest = text
            .line_digest(*lines)
            .ok_or(EvidenceRejection::LinesOutsideFile)?;
        let precision = match &proposal.quote {
            Some(quote) if !quotes(&excerpt, quote.as_str()) => AnchorPrecision::Approximate,
            _ => AnchorPrecision::Exact,
        };
        let touches_change = (lines.start()..=lines.end())
            .any(|line| file.hunks.iter().any(|hunk| hunk.contains(*side, line)));
        Ok(Evidence {
            id: evidence_id(path, *side, blob, *lines, proposal),
            kind: if touches_change {
                EvidenceKind::Diff
            } else {
                EvidenceKind::Source
            },
            anchor: CodeAnchor {
                path: path.clone(),
                side: *side,
                commit: self.snapshot.commit(*side).clone(),
                blob: blob.clone(),
                lines: *lines,
                precision,
            },
            content_digest,
            note: proposal.note.clone(),
            provenance,
            recorded_at: now,
            receipt: None,
        })
    }

    /// Reads an anchor's lines again, and checks them against the digest taken when the evidence
    /// was recorded. `None` means the source is gone or isn't what was cited.
    pub fn excerpt(&self, evidence: &Evidence) -> Option<String> {
        let text = self.texts.get(&evidence.anchor.blob)?;
        let lines = evidence.anchor.lines;
        (text.line_digest(lines)? == evidence.content_digest)
            .then(|| text.excerpt(lines))
            .flatten()
            .map(std::borrow::Cow::into_owned)
    }
}

/// Whether `quote` appears in `excerpt`, ignoring space at line ends.
fn quotes(excerpt: &str, quote: &str) -> bool {
    let trimmed = |text: &str| {
        text.lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n")
    };
    trimmed(excerpt).contains(trimmed(quote).trim())
}

/// The same citation of the same blob gets the same identifier in every run.
fn evidence_id(
    path: &RepoPath,
    side: Side,
    blob: &ObjectId,
    lines: LineRange,
    proposal: &EvidenceProposal,
) -> EvidenceId {
    let (start, end) = (lines.start().to_string(), lines.end().to_string());
    let note = proposal.note.as_ref().map_or("", |note| note.as_str());
    let digest = ContentDigest::of_fields([
        path.as_str(),
        side.as_str(),
        blob.as_str(),
        &start,
        &end,
        note,
    ]);
    EvidenceId::from_digest("evidence", &digest)
}

/// What a newer snapshot of the same review means for an anchor.
pub fn anchor_state(anchor: &CodeAnchor, newer: &ReviewSnapshot) -> AnchorState {
    match newer.file(anchor.side, &anchor.path) {
        None => AnchorState::Unmapped,
        Some(file) if file.blob(anchor.side) == Some(&anchor.blob) => AnchorState::Current,
        Some(_) => AnchorState::Stale,
    }
}
