//! Checks a provider's messages against the protocol and the snapshot, one at a time.

use std::collections::{BTreeMap, BTreeSet};

use docket_domain::anchor::CodeAnchor;
use docket_domain::digest::ContentDigest;
use docket_domain::evidence::{Evidence, Provenance};
use docket_domain::finding::{Finding, FindingFingerprint, Support};
use docket_domain::id::{EventId, EvidenceId, FindingId, ProviderRef, ReviewId, RunId, SurfaceId};
use docket_domain::path::ObjectId;
use docket_domain::protocol::{
    Completion, DecodeError, EventBody, EvidenceProposal, FindingProposal, MAX_EVENTS_PER_RUN,
    Progress, ProviderEvent, SurfaceProposal,
};
use docket_domain::run::{FailureCategory, ProviderIdentity, RunStatus};
use docket_domain::time::UnixMillis;
use docket_evidence::{EvidenceRejection, EvidenceSource};
use docket_surfaces::{SurfaceDocument, SurfaceError};

/// The provider broke the protocol. The run can't go on.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProtocolViolation {
    #[error(transparent)]
    Decode(#[from] DecodeError),
    #[error("the message belongs to another run")]
    WrongRun,
    #[error("the message is about other commits")]
    WrongSnapshot,
    #[error("message {expected} is missing; {actual} came instead")]
    SequenceGap { expected: u32, actual: u32 },
    #[error("two different messages have the number {0}")]
    SequenceReused(u32),
    #[error("the provider sent results before introducing itself")]
    NotStarted,
    #[error("the provider introduced itself twice")]
    StartedTwice,
    #[error("the run sent more than {MAX_EVENTS_PER_RUN} messages")]
    TooManyEvents,
    #[error("two proposals share the name {0}")]
    ReferenceReused(ProviderRef),
}

/// What one message amounted to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IntakeStep {
    /// A repeated delivery, something already known, or a message after the end.
    Nothing,
    Started(ProviderIdentity),
    Progress(Progress),
    Evidence(Evidence),
    EvidenceRejected(EvidenceRejection),
    Finding(Finding),
    Surface {
        id: SurfaceId,
        document: Result<SurfaceDocument<EvidenceId, FindingId>, SurfaceError>,
    },
    Finished(RunStatus),
}

/// The state of one run's conversation.
#[derive(Debug)]
pub struct RunIntake {
    review_id: ReviewId,
    run_id: RunId,
    base: ObjectId,
    head: ObjectId,
    provider: Option<ProviderIdentity>,
    next_sequence: u32,
    seen: BTreeSet<EventId>,
    finished: bool,
    evidence_refs: BTreeMap<ProviderRef, Option<EvidenceId>>,
    evidence: BTreeMap<EvidenceId, Evidence>,
    finding_refs: BTreeMap<ProviderRef, FindingId>,
    /// The normalized title of each finding, to tell a repetition from a second finding.
    findings: BTreeMap<FindingId, String>,
    surface_refs: BTreeSet<ProviderRef>,
}

impl RunIntake {
    pub fn new(review_id: ReviewId, run_id: RunId, base: ObjectId, head: ObjectId) -> Self {
        Self {
            review_id,
            run_id,
            base,
            head,
            provider: None,
            next_sequence: 0,
            seen: BTreeSet::new(),
            finished: false,
            evidence_refs: BTreeMap::new(),
            evidence: BTreeMap::new(),
            finding_refs: BTreeMap::new(),
            findings: BTreeMap::new(),
            surface_refs: BTreeSet::new(),
        }
    }

    /// Checks one encoded message.
    pub fn accept(
        &mut self,
        message: &[u8],
        source: &EvidenceSource<'_>,
        now: UnixMillis,
    ) -> Result<IntakeStep, ProtocolViolation> {
        let event = ProviderEvent::decode(message)?;
        if event.review_id != self.review_id || event.run_id != self.run_id {
            return Err(ProtocolViolation::WrongRun);
        }
        if event.snapshot.base_sha != self.base || event.snapshot.head_sha != self.head {
            return Err(ProtocolViolation::WrongSnapshot);
        }
        if self.finished {
            return Ok(IntakeStep::Nothing);
        }
        if event.sequence < self.next_sequence {
            return if self.seen.contains(&event.event_id) {
                Ok(IntakeStep::Nothing)
            } else {
                Err(ProtocolViolation::SequenceReused(event.sequence))
            };
        }
        if event.sequence > self.next_sequence {
            return Err(ProtocolViolation::SequenceGap {
                expected: self.next_sequence,
                actual: event.sequence,
            });
        }
        if event.sequence >= MAX_EVENTS_PER_RUN {
            return Err(ProtocolViolation::TooManyEvents);
        }
        self.next_sequence += 1;
        self.seen.insert(event.event_id);
        self.admit(event.body, source, now)
    }

    fn admit(
        &mut self,
        body: EventBody,
        source: &EvidenceSource<'_>,
        now: UnixMillis,
    ) -> Result<IntakeStep, ProtocolViolation> {
        // A provider may fail before it can introduce itself.
        let Some(provider) = &self.provider else {
            return match body {
                EventBody::RunStarted(provider) => {
                    self.provider = Some(provider.clone());
                    Ok(IntakeStep::Started(provider))
                }
                EventBody::RunFailed(_) | EventBody::RunCancelled(_) => Ok(self.finish(body)),
                _ => Err(ProtocolViolation::NotStarted),
            };
        };
        match body {
            EventBody::RunStarted(_) => Err(ProtocolViolation::StartedTwice),
            EventBody::RunProgress(progress) => Ok(IntakeStep::Progress(progress)),
            EventBody::EvidenceProposed(proposal) => {
                let provenance = Provenance::Provider {
                    run_id: self.run_id.clone(),
                    provider: provider.name.clone(),
                };
                self.admit_evidence(&proposal, provenance, source, now)
            }
            EventBody::FindingProposed(proposal) => self.admit_finding(proposal),
            EventBody::SurfaceProposed(proposal) => self.admit_surface(&proposal),
            EventBody::RunCompleted(_) | EventBody::RunFailed(_) | EventBody::RunCancelled(_) => {
                Ok(self.finish(body))
            }
        }
    }

    fn finish(&mut self, body: EventBody) -> IntakeStep {
        self.finished = true;
        IntakeStep::Finished(match body {
            // This version can't show a gap beside a finished run, and must not hide it.
            EventBody::RunCompleted(Completion {
                gaps: Some(gaps), ..
            }) => RunStatus::Failed {
                category: FailureCategory::Protocol,
                message: gaps,
                retryable: false,
            },
            EventBody::RunCompleted(completion) => RunStatus::Completed {
                usage: completion.usage,
            },
            EventBody::RunFailed(failure) => RunStatus::Failed {
                category: failure.category,
                message: failure.message,
                retryable: failure.retryable,
            },
            _ => RunStatus::Cancelled,
        })
    }

    fn admit_evidence(
        &mut self,
        proposal: &EvidenceProposal,
        provenance: Provenance,
        source: &EvidenceSource<'_>,
        now: UnixMillis,
    ) -> Result<IntakeStep, ProtocolViolation> {
        let reference = proposal.evidence_ref.clone();
        if self.evidence_refs.contains_key(&reference) {
            return Err(ProtocolViolation::ReferenceReused(reference));
        }
        match source.resolve(proposal, provenance, now) {
            Ok(evidence) => {
                let id = evidence.id.clone();
                self.evidence_refs.insert(reference, Some(id.clone()));
                if self.evidence.contains_key(&id) {
                    return Ok(IntakeStep::Nothing);
                }
                self.evidence.insert(id, evidence.clone());
                Ok(IntakeStep::Evidence(evidence))
            }
            Err(rejection) => {
                self.evidence_refs.insert(reference, None);
                Ok(IntakeStep::EvidenceRejected(rejection))
            }
        }
    }

    fn admit_finding(
        &mut self,
        proposal: FindingProposal,
    ) -> Result<IntakeStep, ProtocolViolation> {
        if self.finding_refs.contains_key(&proposal.finding_ref) {
            return Err(ProtocolViolation::ReferenceReused(proposal.finding_ref));
        }
        // Citations that didn't resolve are dropped, and the support drops with them.
        let mut evidence_ids: Vec<EvidenceId> = Vec::new();
        for reference in &proposal.evidence_refs {
            if let Some(Some(id)) = self.evidence_refs.get(reference)
                && !evidence_ids.contains(id)
            {
                evidence_ids.push(id.clone());
            }
        }
        let cited = || evidence_ids.iter().filter_map(|id| self.evidence.get(id));
        let support = Support::from_evidence(cited());
        let primary: Option<(&CodeAnchor, &ContentDigest)> = cited()
            .next()
            .map(|evidence| (&evidence.anchor, &evidence.content_digest));
        let title = proposal.title.as_str().trim().to_lowercase();
        let mut fingerprint = FindingFingerprint {
            review_id: &self.review_id,
            category: proposal.category,
            primary,
            title: &proposal.title,
            ordinal: 0,
        };
        let id = loop {
            let id = fingerprint.finding_id();
            match self.findings.get(&id) {
                None => break id,
                Some(known) if *known == title => {
                    self.finding_refs.insert(proposal.finding_ref, id);
                    return Ok(IntakeStep::Nothing);
                }
                Some(_) => fingerprint.ordinal += 1,
            }
        };
        self.findings.insert(id.clone(), title);
        self.finding_refs.insert(proposal.finding_ref, id.clone());
        Ok(IntakeStep::Finding(Finding {
            id,
            run_id: self.run_id.clone(),
            title: proposal.title,
            category: proposal.category,
            severity: proposal.severity,
            confidence: proposal.confidence,
            claim: proposal.claim,
            hypothesis: proposal.hypothesis,
            evidence_ids,
            support,
            suggested_verification: proposal.suggested_verification,
        }))
    }

    fn admit_surface(
        &mut self,
        proposal: &SurfaceProposal,
    ) -> Result<IntakeStep, ProtocolViolation> {
        if !self.surface_refs.insert(proposal.surface_ref.clone()) {
            return Err(ProtocolViolation::ReferenceReused(
                proposal.surface_ref.clone(),
            ));
        }
        let evidence = self
            .evidence_refs
            .iter()
            .filter_map(|(reference, id)| Some((reference.clone(), id.clone()?)))
            .collect();
        let document = docket_surfaces::parse(&proposal.document)
            .and_then(|document| docket_surfaces::bind(document, &evidence, &self.finding_refs));
        let digest =
            ContentDigest::of_fields([self.run_id.as_str(), proposal.surface_ref.as_str()]);
        Ok(IntakeStep::Surface {
            id: SurfaceId::from_digest("surface", &digest),
            document,
        })
    }
}
