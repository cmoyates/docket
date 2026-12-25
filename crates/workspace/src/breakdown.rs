//! What a change does, item by item: the first thing a reviewer sees. It comes from comparing
//! syntax trees, so it needs no provider.
//!
//! It stands in front of the diff, so it must not hide anything: every changed line belongs to an
//! item, and what can't be tied to a function, type or test is an item of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::thread;
use std::time::Duration;

use docket_domain::anchor::{LineRange, Side};
use docket_domain::path::{ObjectId, RepoPath};
use docket_domain::snapshot::{ChangedFile, FileStatus, ReviewSnapshot};
use docket_domain::source::SourceText;
use docket_semantic::{
    ChangeKind, FileVersions, Language, Place, Symbol, SymbolChange, SymbolKind, compare,
};

use crate::model::Target;
use crate::open_review::Sources;

/// The most items that are kept. The diff has the rest.
const MAX_ITEMS: usize = 300;
/// The most calls that are named for one item.
const MAX_CALLS: usize = 6;

/// What kind of change an item is, in the order in which they matter to a reviewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    /// Exported code that has to be used differently.
    Interface,
    Implementation,
    Removed,
    Added,
    Moved,
    Tests,
    /// What no other section accounts for.
    Other,
}

impl Section {
    pub const ALL: [Self; 7] = [
        Self::Interface,
        Self::Implementation,
        Self::Removed,
        Self::Added,
        Self::Moved,
        Self::Tests,
        Self::Other,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Interface => "Interface changed",
            Self::Implementation => "Implementation changed",
            Self::Removed => "Removed",
            Self::Added => "Added",
            Self::Moved => "Moved or renamed",
            Self::Tests => "Tests",
            Self::Other => "Everything else",
        }
    }

    pub const fn explanation(self) -> &'static str {
        match self {
            Self::Interface => "Exported code whose declaration is different. Check who uses it.",
            Self::Implementation => "Still there, with different code.",
            Self::Removed => "Gone from the changed files.",
            Self::Added => "New in the changed files.",
            Self::Moved => "The same code in another place, or under another name.",
            Self::Tests => "Added, changed and removed tests. None was run.",
            Self::Other => {
                "Changes that belong to no function, type or test above. Read them in the diff."
            }
        }
    }
}

/// One thing that changed. Its texts come from the change and are not safe to draw as they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) section: Section,
    pub(crate) name: String,
    pub(crate) what: String,
    /// What it does differently, as far as names tell.
    pub(crate) effects: Vec<String>,
    pub(crate) old: Option<Target>,
    pub(crate) new: Option<Target>,
}

impl Item {
    /// Where to look: the new version, or the old one if there is no other.
    pub(crate) fn target(&self) -> Option<&Target> {
        self.new.as_ref().or(self.old.as_ref())
    }

    /// How many lines the item has on `side`, if `lines` of `path` touch it.
    fn touches(&self, side: Side, path: &RepoPath, lines: LineRange) -> Option<u32> {
        let target = match side {
            Side::Old => self.old.as_ref(),
            Side::New => self.new.as_ref(),
        }?;
        if target.path != *path {
            return None;
        }
        match target.lines {
            None => Some(u32::MAX),
            Some(own) => {
                (own.start() <= lines.end() && lines.start() <= own.end()).then(|| own.line_count())
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Breakdown {
    /// In the order of their sections, then of the files and lines.
    pub(crate) items: Vec<Item>,
    /// How many were left out.
    pub(crate) hidden: usize,
}

impl Breakdown {
    pub(crate) fn new(snapshot: &ReviewSnapshot, texts: &BTreeMap<ObjectId, SourceText>) -> Self {
        let files: Vec<File<'_>> = snapshot
            .files
            .iter()
            .map(|file| File {
                changed: file,
                old: file.blob(Side::Old).and_then(|blob| texts.get(blob)),
                new: file.blob(Side::New).and_then(|blob| texts.get(blob)),
            })
            .collect();
        let versions: Vec<FileVersions> = files
            .iter()
            .map(|file| FileVersions::read(file.changed, |side| file.text(side)))
            .collect();
        let sources: BTreeMap<(Side, &RepoPath), &SourceText> = files
            .iter()
            .flat_map(|file| {
                [Side::Old, Side::New]
                    .into_iter()
                    .filter_map(|side| Some(((side, file.changed.path(side)?), file.text(side)?)))
            })
            .collect();
        let changes = with_notes(compare(&versions), &versions);
        let changes = without_repetition(changes, &sources);

        let mut covered = Covered::default();
        for change in &changes {
            covered.add(Side::Old, change.old.as_ref());
            covered.add(Side::New, change.new.as_ref());
        }
        let order: BTreeMap<&RepoPath, usize> = files
            .iter()
            .enumerate()
            .flat_map(|(position, file)| {
                [Side::Old, Side::New]
                    .into_iter()
                    .filter_map(move |side| Some((file.changed.path(side)?, position)))
            })
            .collect();
        let mut items: Vec<Item> = changes.iter().filter_map(item).collect();
        items.extend(
            files
                .iter()
                .zip(&versions)
                .flat_map(|(file, versions)| other(file, versions, &covered)),
        );
        items.sort_by_key(|item| {
            let place = item.target().map(|target| {
                (
                    order.get(&target.path).copied(),
                    target.lines.map(LineRange::start),
                )
            });
            (item.section, place)
        });
        let hidden = items.len().saturating_sub(MAX_ITEMS);
        items.truncate(MAX_ITEMS);
        Self { items, hidden }
    }

    /// The item that `lines` belong to: the smallest that they touch.
    pub(crate) fn item_at(&self, side: Side, path: &RepoPath, lines: LineRange) -> Option<usize> {
        self.items
            .iter()
            .enumerate()
            .filter_map(|(position, item)| Some((item.touches(side, path, lines)?, position)))
            .min()
            .map(|(_, position)| position)
    }
}

struct File<'a> {
    changed: &'a ChangedFile,
    old: Option<&'a SourceText>,
    new: Option<&'a SourceText>,
}

impl<'a> File<'a> {
    const fn text(&self, side: Side) -> Option<&'a SourceText> {
        match side {
            Side::Old => self.old,
            Side::New => self.new,
        }
    }
}

type SourceIndex<'a> = BTreeMap<(Side, &'a RepoPath), &'a SourceText>;

fn line(source: &SourceText, number: u32) -> Option<&[u8]> {
    source.line_bytes(LineRange::new(number, number).ok()?)
}

/// Adds the comments and attributes right above a symbol to its lines. The parser says which lines
/// hold nothing else, so that code behind a comment is not taken for a part of it.
fn with_notes(mut changes: Vec<SymbolChange>, versions: &[FileVersions]) -> Vec<SymbolChange> {
    let notes: BTreeMap<(Side, &RepoPath), &BTreeSet<u32>> = versions
        .iter()
        .flat_map(|file| [(Side::Old, &file.old), (Side::New, &file.new)])
        .filter_map(|(side, version)| {
            let (path, symbols) = version.as_ref()?;
            Some(((side, path), &symbols.notes))
        })
        .collect();
    let extend = |side: Side, (place, symbol): &mut (Place, Symbol)| {
        let Some(notes) = notes.get(&(side, &place.path)) else {
            return;
        };
        let mut start = place.lines.start();
        while symbol.starts_line && start > 1 && notes.contains(&(start - 1)) {
            start -= 1;
        }
        if let Ok(lines) = LineRange::new(start, place.lines.end()) {
            place.lines = lines;
        }
    };
    for change in &mut changes {
        if let Some(old) = &mut change.old {
            extend(Side::Old, old);
        }
        if let Some(new) = &mut change.new {
            extend(Side::New, new);
        }
    }
    changes
}

/// The name of what `symbol` is declared in.
fn container(symbol: &Symbol) -> Option<&str> {
    symbol.name.rsplit_once('.').map(|(container, _)| container)
}

const fn within(inner: LineRange, outer: LineRange) -> bool {
    outer.start() <= inner.start() && inner.end() <= outer.end()
}

/// Leaves out what another item already says: the members of a new or removed type, and a type
/// in which only members that are listed changed.
fn without_repetition(changes: Vec<SymbolChange>, sources: &SourceIndex<'_>) -> Vec<SymbolChange> {
    type Version = Option<(Place, Symbol)>;
    let versions = |change: &SymbolChange| -> [(Side, Version); 2] {
        [
            (Side::Old, change.old.clone()),
            (Side::New, change.new.clone()),
        ]
    };
    // Where each listed type is, by name.
    let mut types: BTreeMap<(Side, RepoPath, String), (ChangeKind, LineRange)> = BTreeMap::new();
    for change in &changes {
        for (side, version) in versions(change) {
            if let Some((place, symbol)) = version
                && symbol.kind == SymbolKind::Type
            {
                types.insert((side, place.path, symbol.name), (change.kind, place.lines));
            }
        }
    }
    let mut members = Covered::default();
    let mut repeats = Vec::with_capacity(changes.len());
    for change in &changes {
        let mut repeated = false;
        for (side, version) in versions(change) {
            let Some((place, symbol)) = version else {
                continue;
            };
            let outer = container(&symbol)
                .and_then(|name| types.get(&(side, place.path.clone(), name.to_owned())))
                .filter(|(_, lines)| within(place.lines, *lines));
            if let Some((kind, _)) = outer {
                repeated |= *kind == change.kind
                    && matches!(change.kind, ChangeKind::Added | ChangeKind::Removed);
                members.add(side, Some(&(place, symbol)));
            }
        }
        repeats.push(repeated);
    }
    changes
        .into_iter()
        .zip(repeats)
        .filter(|(change, repeated)| !repeated && !only_members_changed(change, &members, sources))
        .map(|(change, _)| change)
        .collect()
}

fn only_members_changed(
    change: &SymbolChange,
    members: &Covered,
    sources: &SourceIndex<'_>,
) -> bool {
    let (ChangeKind::BodyChanged, Some((old, symbol)), Some((new, _))) =
        (change.kind, &change.old, &change.new)
    else {
        return false;
    };
    let rest = |side, place: &Place| {
        let source = sources.get(&(side, &place.path)).copied();
        members.rest(side, &place.path, source, place.lines)
    };
    symbol.kind == SymbolKind::Type
        && leftover(&rest(Side::Old, old), &rest(Side::New, new)) == (None, None)
}

/// The lines that items account for.
#[derive(Default)]
struct Covered(BTreeMap<(Side, RepoPath), Vec<LineRange>>);

impl Covered {
    fn add(&mut self, side: Side, version: Option<&(Place, Symbol)>) {
        let Some((place, symbol)) = version else {
            return;
        };
        let ranges = self.0.entry((side, place.path.clone())).or_default();
        // A line that it shares with other code is not accounted for by the symbol alone.
        let start = place.lines.start() + u32::from(!symbol.starts_line);
        let end = place.lines.end() - u32::from(!symbol.ends_line);
        ranges.extend(LineRange::new(start, end));
    }

    /// The lines of `range` that no item accounts for. Empty lines don't count.
    fn rest<'a>(
        &self,
        side: Side,
        path: &RepoPath,
        source: Option<&'a SourceText>,
        range: LineRange,
    ) -> Vec<(u32, &'a [u8])> {
        let Some(source) = source else {
            return Vec::new();
        };
        let mut ranges: Vec<LineRange> = self
            .0
            .get(&(side, path.clone()))
            .into_iter()
            .flatten()
            .copied()
            .filter(|covered| covered.end() >= range.start() && covered.start() <= range.end())
            .collect();
        ranges.sort_unstable();
        let mut rest = Vec::new();
        let mut number = range.start();
        let mut ranges = ranges.into_iter().peekable();
        while number <= range.end() {
            while ranges.next_if(|covered| covered.end() < number).is_some() {}
            if let Some(covered) = ranges.peek()
                && covered.contains(number)
            {
                number = covered.end().saturating_add(1);
                continue;
            }
            // Past the end of the file there is nothing more to account for.
            let Some(text) = line(source, number) else {
                break;
            };
            let text = text.strip_suffix(b"\n").unwrap_or(text);
            if !text.trim_ascii().is_empty() {
                rest.push((number, text));
            }
            number += 1;
        }
        rest
    }
}

/// The lines of each version from the first difference to the last. Both are `None` if they read
/// the same.
fn leftover(
    mut old: &[(u32, &[u8])],
    mut new: &[(u32, &[u8])],
) -> (Option<LineRange>, Option<LineRange>) {
    while let ([(_, one), old_rest @ ..], [(_, other), new_rest @ ..]) = (old, new)
        && one == other
    {
        (old, new) = (old_rest, new_rest);
    }
    while let ([old_rest @ .., (_, one)], [new_rest @ .., (_, other)]) = (old, new)
        && one == other
    {
        (old, new) = (old_rest, new_rest);
    }
    let range = |lines: &[(u32, &[u8])]| LineRange::new(lines.first()?.0, lines.last()?.0).ok();
    (range(old), range(new))
}

fn target((place, _): &(Place, Symbol)) -> Target {
    Target {
        path: place.path.clone(),
        side: Side::New,
        lines: Some(place.lines),
    }
}

/// `None` can't happen: a change has at least one version.
fn item(change: &SymbolChange) -> Option<Item> {
    let symbol = change.symbol()?;
    let was_exported = change.old.as_ref().is_some_and(|(_, old)| old.exported);
    let exported = was_exported || symbol.exported;
    let section = match change.kind {
        _ if symbol.kind == SymbolKind::Test => Section::Tests,
        ChangeKind::Added => Section::Added,
        ChangeKind::Removed => Section::Removed,
        ChangeKind::Moved if !declared_differently(change) => Section::Moved,
        ChangeKind::Moved | ChangeKind::SignatureChanged | ChangeKind::SignatureAndBodyChanged
            if exported =>
        {
            Section::Interface
        }
        ChangeKind::Moved
        | ChangeKind::SignatureChanged
        | ChangeKind::SignatureAndBodyChanged
        | ChangeKind::BodyChanged => Section::Implementation,
    };
    let kind = match symbol.kind {
        SymbolKind::Function => "function",
        SymbolKind::Method => "method",
        SymbolKind::Type => "type",
        SymbolKind::Constant => "constant",
        SymbolKind::Test => "test",
    };
    let kind = if exported {
        format!("exported {kind}")
    } else {
        kind.to_owned()
    };
    Some(Item {
        section,
        name: symbol.name.clone(),
        what: format!("{kind} · {}", change.kind.as_str()),
        effects: effects(change),
        old: change.old.as_ref().map(|old| Target {
            side: Side::Old,
            ..target(old)
        }),
        new: change.new.as_ref().map(target),
    })
}

/// Whether more than its name and place is different about a symbol that moved.
fn declared_differently(change: &SymbolChange) -> bool {
    let (Some((_, old)), Some((_, new))) = (&change.old, &change.new) else {
        return false;
    };
    old.declaration != new.declaration || old.exported != new.exported
}

/// How the two versions of a symbol differ, as far as names tell.
fn effects(change: &SymbolChange) -> Vec<String> {
    let (Some((old_place, old)), Some((new_place, new))) = (&change.old, &change.new) else {
        return Vec::new();
    };
    let mut effects = Vec::new();
    if change.kind == ChangeKind::Moved {
        if old.name != new.name {
            effects.push(format!("Was called {}", old.name));
        }
        if old_place.path != new_place.path {
            effects.push(format!("Was in {}", old_place.path.as_str()));
        }
        if old.declaration != new.declaration {
            effects.push("Its declaration is different too".to_owned());
        }
    }
    match (old.exported, new.exported) {
        (false, true) => effects.push("Is now exported".to_owned()),
        (true, false) => effects.push("Is no longer exported".to_owned()),
        _ => {}
    }
    for (words, from, to) in [("No longer calls", new, old), ("Now calls", old, new)] {
        let known: BTreeSet<&str> = from.calls.iter().map(|call| call.name.as_str()).collect();
        let mut names: Vec<&str> = Vec::new();
        for call in &to.calls {
            let name = call.name.as_str();
            // One more than is shown, to know that there are others.
            if names.len() <= MAX_CALLS && !known.contains(name) && !names.contains(&name) {
                names.push(name);
            }
        }
        if names.is_empty() {
            continue;
        }
        let more = if names.len() > MAX_CALLS {
            " and others"
        } else {
            ""
        };
        names.truncate(MAX_CALLS);
        effects.push(format!("{words} {}{more}", names.join(", ")));
    }
    effects
}

/// What changed in a file beyond its symbols, if anything did.
fn other(file: &File<'_>, versions: &FileVersions, covered: &Covered) -> Vec<Item> {
    let changed = file.changed;
    let mut notes: Vec<String> = Vec::new();
    match (changed.status, &changed.old_path) {
        (FileStatus::Renamed, Some(old)) => notes.push(format!("renamed from {}", old.as_str())),
        (FileStatus::Copied, Some(old)) => notes.push(format!("copied from {}", old.as_str())),
        (FileStatus::TypeChanged, _) => notes.push("became another kind of file".to_owned()),
        _ => {}
    }
    let edited = changed.additions > 0 || changed.deletions > 0;
    let unread = [Side::Old, Side::New].into_iter().any(|side| {
        let read = match side {
            Side::Old => &versions.old,
            Side::New => &versions.new,
        };
        changed.path(side).is_some() && read.is_none()
    });
    let mut places = Vec::new();
    if changed.binary {
        notes.push("binary file".to_owned());
    } else if edited && unread {
        let known = [Side::Old, Side::New]
            .into_iter()
            .filter_map(|side| changed.path(side))
            .all(|path| Language::of(path).is_some());
        notes.push(
            if known {
                "could not be read as code"
            } else {
                "not a language that Docket breaks down"
            }
            .to_owned(),
        );
    } else if edited {
        let incomplete = [&versions.old, &versions.new]
            .into_iter()
            .flatten()
            .any(|(_, symbols)| symbols.has_errors);
        if incomplete {
            notes.push("parts could not be parsed, so items may be missing".to_owned());
        }
        if changed.whitespace_only {
            notes.push("whitespace only".to_owned());
        } else {
            places = uncovered(file, covered);
            if places.is_empty() && !covered.has(changed) {
                notes.push("a change that Docket can't describe".to_owned());
            }
        }
    } else if notes.is_empty() {
        notes.push(match changed.status {
            FileStatus::Added => "new, without any lines".to_owned(),
            FileStatus::Deleted => "deleted, had no lines".to_owned(),
            _ => "no line changed".to_owned(),
        });
    }
    let entry = |what: String, old: Option<Target>, new: Option<Target>| Item {
        section: Section::Other,
        name: changed.display_path().to_owned(),
        what,
        effects: Vec::new(),
        old,
        new,
    };
    let target = |side: Side, lines: Option<LineRange>| {
        Some(Target {
            path: changed.path(side)?.clone(),
            side,
            lines,
        })
    };
    let about_file = (!notes.is_empty()).then(|| {
        entry(
            notes.join(" · "),
            target(Side::Old, None),
            target(Side::New, None),
        )
    });
    let about_lines = places.into_iter().map(|(old, new)| {
        entry(
            "imports, comments or other lines outside the items above".to_owned(),
            old.and_then(|lines| target(Side::Old, Some(lines))),
            new.and_then(|lines| target(Side::New, Some(lines))),
        )
    });
    about_file.into_iter().chain(about_lines).collect()
}

/// Every place in a file where lines changed that no item accounts for.
fn uncovered(file: &File<'_>, covered: &Covered) -> Vec<(Option<LineRange>, Option<LineRange>)> {
    let hunks = file.changed.hunks.iter();
    hunks
        .map(|hunk| {
            let rest = |side: Side, start: u32, count: u32| {
                let end = start.checked_add(count.checked_sub(1)?)?;
                let lines = LineRange::new(start, end).ok()?;
                Some(covered.rest(side, file.changed.path(side)?, file.text(side), lines))
            };
            let old = rest(Side::Old, hunk.old_start, hunk.old_count).unwrap_or_default();
            let new = rest(Side::New, hunk.new_start, hunk.new_count).unwrap_or_default();
            leftover(&old, &new)
        })
        .filter(|place| *place != (None, None))
        .collect()
}

impl Covered {
    fn has(&self, file: &ChangedFile) -> bool {
        [Side::Old, Side::New].into_iter().any(|side| {
            file.path(side)
                .is_some_and(|path| self.0.contains_key(&(side, path.clone())))
        })
    }
}

/// The breakdown of an open review, which is read on a thread of its own: a change can be large,
/// and the window must not wait for it.
#[derive(Debug)]
pub(crate) enum Reading {
    Underway(Receiver<Breakdown>),
    Done(Breakdown),
    /// There is no source to read, or reading it failed.
    Impossible,
}

impl Reading {
    /// How long opening a review waits. Most changes are read by then, and appear at once.
    const PATIENCE: Duration = Duration::from_millis(30);

    pub(crate) fn start(snapshot: &ReviewSnapshot, sources: &Sources) -> Self {
        let Sources::Loaded(texts) = sources else {
            return Self::Impossible;
        };
        let (sender, receiver) = mpsc::channel();
        let (snapshot, texts) = (snapshot.clone(), texts.clone());
        let started = thread::Builder::new()
            .name("breakdown".to_owned())
            .spawn(move || {
                // Nobody listens any more if the review was closed.
                let _closed = sender.send(Breakdown::new(&snapshot, &texts));
            });
        if started.is_err() {
            return Self::Impossible;
        }
        let mut reading = Self::Underway(receiver);
        reading.wait(Self::PATIENCE);
        reading
    }

    /// Takes in the result if it is there. Returns whether that changed anything.
    pub(crate) fn poll(&mut self) -> bool {
        let Self::Underway(receiver) = self else {
            return false;
        };
        *self = match receiver.try_recv() {
            Ok(breakdown) => Self::Done(breakdown),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Self::Impossible,
        };
        true
    }

    /// Waits for the result, but no longer than `limit`.
    pub(crate) fn wait(&mut self, limit: Duration) {
        let Self::Underway(receiver) = self else {
            return;
        };
        *self = match receiver.recv_timeout(limit) {
            Ok(breakdown) => Self::Done(breakdown),
            Err(RecvTimeoutError::Timeout) => return,
            Err(RecvTimeoutError::Disconnected) => Self::Impossible,
        };
    }

    pub(crate) const fn done(&self) -> Option<&Breakdown> {
        match self {
            Self::Done(breakdown) => Some(breakdown),
            Self::Underway(_) | Self::Impossible => None,
        }
    }
}

#[cfg(test)]
mod tests;
