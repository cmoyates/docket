//! Citations of the auth-regression fixture, honest and otherwise.

use docket_domain::anchor::{AnchorPrecision, AnchorState, LineRange, Side};
use docket_domain::evidence::{Evidence, EvidenceKind, Provenance};
use docket_domain::id::ProviderRef;
use docket_domain::path::RepoPath;
use docket_domain::protocol::EvidenceProposal;
use docket_domain::text::Prose;
use docket_domain::time::UnixMillis;
use docket_evidence::{EvidenceRejection, EvidenceSource, anchor_state};
use docket_fixtures::auth_regression;
use docket_git::{LoadedSnapshot, Repository};

const PROJECTS: &str = "src/api/projects.ts";

#[cfg(test)]
mod support {
    use super::{
        Evidence, EvidenceProposal, EvidenceRejection, EvidenceSource, LineRange, LoadedSnapshot,
        Prose, Provenance, ProviderRef, RepoPath, Repository, Side, UnixMillis, auth_regression,
    };

    pub(super) fn load(head: &str) -> LoadedSnapshot {
        let directory = tempfile::tempdir().expect("temporary directory");
        auth_regression::build(directory.path()).expect("builds");
        Repository::open(directory.path())
            .expect("opens")
            .snapshot(auth_regression::BASE_BRANCH, head, UnixMillis(0))
            .expect("snapshots")
    }

    pub(super) fn source(loaded: &LoadedSnapshot) -> EvidenceSource<'_> {
        EvidenceSource {
            snapshot: &loaded.snapshot,
            texts: &loaded.sources,
        }
    }

    pub(super) fn cite(
        loaded: &LoadedSnapshot,
        path: &str,
        side: Side,
        lines: (u32, u32),
        quote: Option<&str>,
    ) -> Result<Evidence, EvidenceRejection> {
        let proposal = EvidenceProposal {
            evidence_ref: ProviderRef::new("e1").expect("valid"),
            path: RepoPath::new(path).expect("valid"),
            side,
            lines: LineRange::new(lines.0, lines.1).expect("valid"),
            quote: quote.map(|text| Prose::new(text).expect("valid")),
            note: None,
        };
        source(loaded).resolve(&proposal, Provenance::Human, UnixMillis(0))
    }
}

#[test]
fn a_correct_quote_is_exact_and_pinned_to_the_blob() {
    let loaded = support::load(auth_regression::HEAD_BRANCH);
    let evidence = support::cite(
        &loaded,
        PROJECTS,
        Side::New,
        (28, 28),
        Some("requireSession(context.session, context.now);"),
    )
    .expect("resolves");
    assert_eq!(evidence.anchor.precision, AnchorPrecision::Exact);
    assert_eq!(evidence.kind, EvidenceKind::Diff);
    assert_eq!(evidence.anchor.commit.as_str(), auth_regression::HEAD_SHA);
    assert_eq!(
        support::source(&loaded).excerpt(&evidence).as_deref(),
        Some("  requireSession(context.session, context.now);")
    );
}

#[test]
fn a_wrong_quote_is_only_approximate() {
    let loaded = support::load(auth_regression::HEAD_BRANCH);
    let evidence = support::cite(
        &loaded,
        PROJECTS,
        Side::New,
        (28, 28),
        Some("requireOwner()"),
    );
    assert_eq!(
        evidence.expect("resolves").anchor.precision,
        AnchorPrecision::Approximate
    );
}

#[test]
fn citations_of_nothing_are_refused() {
    let loaded = support::load(auth_regression::HEAD_BRANCH);
    let cite = |path, side, lines| support::cite(&loaded, path, side, lines, None).err();
    assert_eq!(
        cite("src/api/imaginary.ts", Side::New, (1, 1)),
        Some(EvidenceRejection::UnknownFile)
    );
    assert_eq!(
        cite("src/api/legacy.ts", Side::New, (1, 1)),
        Some(EvidenceRejection::UnknownFile),
        "a deleted file has no new side"
    );
    assert_eq!(
        cite("assets/logo.bin", Side::New, (1, 1)),
        Some(EvidenceRejection::UnreadableFile)
    );
    assert_eq!(
        cite(PROJECTS, Side::New, (30, 90)),
        Some(EvidenceRejection::LinesOutsideFile)
    );
    assert_eq!(
        cite(PROJECTS, Side::New, (1, 5_000)),
        Some(EvidenceRejection::TooManyLines)
    );
}

#[test]
fn a_force_push_makes_only_the_touched_anchors_stale() {
    let before = support::load(auth_regression::HEAD_BRANCH);
    let after = support::load(auth_regression::REWRITTEN_BRANCH);
    let state = |path, side| {
        let evidence = support::cite(&before, path, side, (1, 1), None).expect("resolves");
        anchor_state(&evidence.anchor, &after.snapshot)
    };
    assert_eq!(state(PROJECTS, Side::New), AnchorState::Stale);
    assert_eq!(state(PROJECTS, Side::Old), AnchorState::Current);
    assert_eq!(
        state("test/projects.test.ts", Side::New),
        AnchorState::Current
    );
}
