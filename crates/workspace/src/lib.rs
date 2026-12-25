//! Docket without a user interface: the review lifecycle, and everything a screen shows, as plain
//! data. The desktop host only draws [`Screen`]s and sends [`Command`]s.

mod breakdown;
mod kernel;
mod model;
mod open_review;
mod palette;
mod queue;
mod screen;

pub use breakdown::Section;
pub use kernel::{Workspace, WorkspaceError};
pub use model::{Command, Model, ReviewTab, ReviewView, Target};
pub use open_review::{NewReview, OpenReview, Sources};
pub use palette::{PaletteAction, PaletteItem, PaletteResults};
pub use queue::{Queue, QueueRow, QueueSection};
pub use screen::{
    ActivityRow, BreakdownRow, BreakdownView, CommentPreview, EvidenceCard, FileRow, FindingCard,
    FindingRow, InboxRow, InboxScreen, Link, MatrixRowView, Notice, PanelView, ProgressView,
    ReviewScreen, Screen, SurfaceView,
};
