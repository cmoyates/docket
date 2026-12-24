//! The review database: one SQLite file, one writer (ADR 0008).

mod migration;
mod records;
mod store;

pub use records::{
    AuditEntry, AuditKind, ReviewRecord, ReviewSummary, RunOutcome, RunRecord, StoredReview,
    StoredSurface, SurfaceContent,
};
pub use store::{Store, StoreError};
