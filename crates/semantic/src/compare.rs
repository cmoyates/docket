//! Matches the symbols of a change's old and new files.

use std::collections::BTreeMap;

use docket_domain::anchor::{LineRange, Side};
use docket_domain::path::RepoPath;
use docket_domain::snapshot::ChangedFile;
use docket_domain::source::SourceText;

use crate::language::Language;
use crate::symbols::{FileSymbols, Symbol, SymbolKind, extract};

/// What happened to a symbol. Changes to layout and comments alone are not listed at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChangeKind {
    Added,
    Removed,
    /// The same code in another file, or under another name.
    Moved,
    SignatureChanged,
    BodyChanged,
    SignatureAndBodyChanged,
}

impl ChangeKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Moved => "moved or renamed",
            Self::SignatureChanged => "signature changed",
            Self::BodyChanged => "body changed",
            Self::SignatureAndBodyChanged => "signature and body changed",
        }
    }
}

/// Where a version of a symbol is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: RepoPath,
    pub lines: LineRange,
}

/// One changed symbol, with both of its versions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolChange {
    pub kind: ChangeKind,
    pub old: Option<(Place, Symbol)>,
    pub new: Option<(Place, Symbol)>,
}

impl SymbolChange {
    /// The version to name it by: the new one, or the old one if it was removed.
    pub fn symbol(&self) -> Option<&Symbol> {
        self.new
            .as_ref()
            .or(self.old.as_ref())
            .map(|(_, symbol)| symbol)
    }
}

/// Both versions of one changed file.
#[derive(Clone, Debug, Default)]
pub struct FileVersions {
    pub old: Option<(RepoPath, FileSymbols)>,
    pub new: Option<(RepoPath, FileSymbols)>,
}

impl FileVersions {
    /// Reads the versions of `file` that `source` has, if they are in a language Docket knows.
    pub fn read<'a>(file: &ChangedFile, source: impl Fn(Side) -> Option<&'a SourceText>) -> Self {
        let version = |side| {
            let path = file.path(side)?;
            Some((path.clone(), extract(source(side)?, Language::of(path)?)?))
        };
        Self {
            old: version(Side::Old),
            new: version(Side::New),
        }
    }
}

type Located = (Place, Symbol);

/// The changed symbols, in the order of the files and then of the lines.
pub fn compare(files: &[FileVersions]) -> Vec<SymbolChange> {
    let mut changes = Vec::new();
    for file in files {
        let mut old = by_name(file.old.as_ref());
        for (key, new) in by_name(file.new.as_ref()) {
            match old.remove(&key) {
                Some(old) => changes.extend(change_between(old, new)),
                None => changes.push(SymbolChange {
                    kind: ChangeKind::Added,
                    old: None,
                    new: Some(new),
                }),
            }
        }
        changes.extend(old.into_values().map(|old| SymbolChange {
            kind: ChangeKind::Removed,
            old: Some(old),
            new: None,
        }));
    }
    join_moves(&mut changes);
    changes
}

/// A file's symbols by name and kind. Repeated names, such as overloads, are told apart by their
/// order.
fn by_name(
    file: Option<&(RepoPath, FileSymbols)>,
) -> BTreeMap<(String, SymbolKind, usize), Located> {
    let mut found = BTreeMap::new();
    let Some((path, contents)) = file else {
        return found;
    };
    for symbol in &contents.symbols {
        let mut key = (symbol.name.clone(), symbol.kind, 0);
        while found.contains_key(&key) {
            key.2 += 1;
        }
        let place = Place {
            path: path.clone(),
            lines: symbol.lines,
        };
        found.insert(key, (place, symbol.clone()));
    }
    found
}

fn change_between(old: Located, new: Located) -> Option<SymbolChange> {
    // Exporting something is a change to how it can be used.
    let same_signature = old.1.signature == new.1.signature && old.1.exported == new.1.exported;
    let kind = match (same_signature, old.1.body == new.1.body) {
        (true, true) => return None,
        (true, false) => ChangeKind::BodyChanged,
        (false, true) => ChangeKind::SignatureChanged,
        (false, false) => ChangeKind::SignatureAndBodyChanged,
    };
    Some(SymbolChange {
        kind,
        old: Some(old),
        new: Some(new),
    })
}

/// Joins a removal and an addition of the same kind with the same body into one move.
fn join_moves(changes: &mut Vec<SymbolChange>) {
    let mut position = 0;
    while position < changes.len() {
        let joined = match &changes[position] {
            SymbolChange {
                kind: ChangeKind::Removed,
                old: Some((_, removed)),
                ..
            } => changes.iter().position(|change| {
                change.kind == ChangeKind::Added
                    && change.new.as_ref().is_some_and(|(_, added)| {
                        added.kind == removed.kind && added.body == removed.body
                    })
            }),
            _ => None,
        };
        match joined {
            Some(added) => {
                let removed = changes.remove(position);
                let added = if added > position { added - 1 } else { added };
                let change = &mut changes[added];
                change.kind = ChangeKind::Moved;
                change.old = removed.old;
            }
            None => position += 1,
        }
    }
}
