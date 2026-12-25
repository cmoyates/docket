//! Generated review panels, as data. A provider composes a document from this closed catalog and
//! Docket's own renderer draws it. There is no code, markup, address or style to run or follow.

mod document;
mod validate;

pub use document::{
    Action, CATALOG_VERSION, CatalogVersion, Component, ComponentNode, CoverageStatus, ItemStatus,
    Label, MatrixCell, MatrixRow, StatusItem, SurfaceDocument, SurfaceText, Tab,
};
pub use validate::{
    MAX_COMPONENTS, MAX_DEPTH, MAX_DOCUMENT_BYTES, MAX_REFERENCES, SurfaceError, bind, parse,
};
