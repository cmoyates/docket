//! What a change does to functions, types and tests, read from syntax trees. It parses single
//! files and resolves nothing, so it knows names, not meanings. Callers must say so.

mod compare;
mod language;
mod symbols;

pub use compare::{ChangeKind, FileVersions, Place, SymbolChange, compare};
pub use language::Language;
pub use symbols::{Call, FileSymbols, Symbol, SymbolKind, extract};
