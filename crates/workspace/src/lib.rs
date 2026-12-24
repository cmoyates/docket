//! Docket without a user interface: the review lifecycle, and everything a screen shows, as plain
//! data. The desktop host only draws [`Screen`]s and sends [`Command`]s.

mod kernel;
mod model;
mod open_review;
mod palette;
mod screen;

pub use kernel::{Workspace, WorkspaceError};
pub use model::{Command, Model, ReviewTab, Target};
pub use open_review::{NewReview, OpenReview, Sources};
pub use palette::{PaletteAction, PaletteItem, PaletteResults};
pub use screen::{
    ActivityRow, CommentPreview, EvidenceCard, FileRow, FindingCard, FindingRow, InboxRow,
    InboxScreen, Link, MatrixRowView, Notice, PanelView, ProgressView, ReviewScreen, Screen,
    SurfaceView,
};
