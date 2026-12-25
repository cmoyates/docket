//! Finds the named things in a file, and what each one calls.

use std::collections::BTreeSet;
use std::rc::Rc;

use docket_domain::anchor::LineRange;
use docket_domain::digest::ContentDigest;
use docket_domain::source::SourceText;
use tree_sitter::{Node, Parser};

use crate::language::Language;

/// The largest file that is parsed, in bytes. A larger one is most likely generated.
const MAX_PARSED_BYTES: usize = 1024 * 1024;

/// The longest single name that is kept, in bytes. A longer one is cut.
const MAX_NAME_BYTES: usize = 256;

/// Containers stop adding to a symbol's name once they are this long, in bytes.
const MAX_CONTAINER_BYTES: usize = 512;

/// How far to look for other code on the line of a symbol, in bytes. Further away counts as code.
const MAX_AROUND: usize = 512;

/// How deep types are listed within types. Reading a type reads all that is in it.
const MAX_TYPE_DEPTH: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SymbolKind {
    Function,
    Method,
    /// A class, interface, struct, enum, trait or type alias.
    Type,
    Constant,
    Test,
}

/// A call by name. What the name refers to is not known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub name: String,
    pub line: u32,
}

/// One named thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    /// With its container, as `Store.save`.
    pub name: String,
    pub kind: SymbolKind,
    /// Whether other files can use it.
    pub exported: bool,
    pub lines: LineRange,
    /// The code before the body, without comments and layout.
    pub signature: ContentDigest,
    /// The signature without the symbol's own name, to compare it after a rename.
    pub declaration: ContentDigest,
    /// Whether its first line holds no code before it.
    pub starts_line: bool,
    /// Whether its last line holds no code after it.
    pub ends_line: bool,
    /// The body, without comments and layout.
    pub body: ContentDigest,
    pub calls: Vec<Call>,
    /// Every name in it, whatever it refers to.
    pub names: BTreeSet<String>,
    /// The lines of `catch` blocks that hold no code.
    pub empty_catches: Vec<u32>,
}

/// What a file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileSymbols {
    pub symbols: Vec<Symbol>,
    /// Comments, each with the lines it covers.
    pub comments: Vec<(LineRange, String)>,
    /// The lines that hold a comment or an attribute and nothing else.
    pub notes: BTreeSet<u32>,
    /// The parser had to skip something. What it found may be incomplete.
    pub has_errors: bool,
}

/// Reads a file's symbols. `None` means that it is too large.
pub fn extract(source: &SourceText, language: Language) -> Option<FileSymbols> {
    if source.bytes().len() > MAX_PARSED_BYTES {
        return None;
    }
    let mut parser = Parser::new();
    parser.set_language(&language.grammar()).ok()?;
    let tree = parser.parse(source.bytes(), None)?;
    let mut reader = Reader {
        text: source.bytes(),
        found: FileSymbols {
            has_errors: tree.root_node().has_error(),
            ..FileSymbols::default()
        },
    };
    // An explicit stack: a deeply nested file must not exhaust the thread's.
    let mut pending = vec![Visit {
        node: tree.root_node(),
        container: Rc::from(""),
        type_depth: 0,
        exported: false,
        is_test: false,
    }];
    while let Some(visit) = pending.pop() {
        reader.visit(&visit, &mut pending);
    }
    reader.found.symbols.sort_by_key(|symbol| symbol.lines);
    reader.found.comments.sort_by_key(|(lines, _)| *lines);
    Some(reader.found)
}

struct Visit<'tree> {
    node: Node<'tree>,
    /// Shared by everything inside the container.
    container: Rc<str>,
    /// How many types it is in.
    type_depth: usize,
    exported: bool,
    /// The attribute before it marks it as a test.
    is_test: bool,
}

struct Reader<'a> {
    text: &'a [u8],
    found: FileSymbols,
}

fn lines(node: Node<'_>) -> Option<LineRange> {
    let line = |row: usize| u32::try_from(row).ok()?.checked_add(1);
    LineRange::new(
        line(node.start_position().row)?,
        line(node.end_position().row)?,
    )
    .ok()
}

fn is_comment(node: Node<'_>) -> bool {
    matches!(node.kind(), "comment" | "line_comment" | "block_comment")
}

fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

/// Every node below `root`, and `root`, in source order.
fn descendants(root: Node<'_>) -> Vec<Node<'_>> {
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        found.push(node);
        let mut cursor = node.walk();
        let before = pending.len();
        pending.extend(node.children(&mut cursor));
        pending[before..].reverse();
    }
    found
}

/// The beginning of `name`, if all of it is too long to be repeated.
fn cut(name: &str) -> &str {
    &name[..name.floor_char_boundary(MAX_NAME_BYTES)]
}

fn qualified(container: &str, name: &str) -> String {
    let name = cut(name);
    if container.is_empty() {
        name.to_owned()
    } else {
        format!("{container}.{name}")
    }
}

/// Whether a Rust item has a visibility.
fn is_public(node: Node<'_>) -> bool {
    children(node)
        .iter()
        .any(|child| child.kind() == "visibility_modifier")
}

impl<'a> Reader<'a> {
    fn text(&self, node: Node<'_>) -> &'a str {
        self.text
            .get(node.byte_range())
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .unwrap_or_default()
    }

    fn visit<'tree>(&mut self, visit: &Visit<'tree>, pending: &mut Vec<Visit<'tree>>) {
        let node = visit.node;
        if is_comment(node) || matches!(node.kind(), "attribute_item" | "decorator") {
            self.add_notes(node);
        }
        if is_comment(node) {
            if let Some(lines) = lines(node) {
                self.found
                    .comments
                    .push((lines, self.text(node).to_owned()));
            }
            return;
        }
        if self.add_leaf(visit) {
            self.comments_inside(node);
            return;
        }
        let (container, type_depth, exported) = self.scope_inside(visit);
        let mut after_test_attribute = false;
        for child in children(node) {
            pending.push(Visit {
                node: child,
                container: Rc::clone(&container),
                type_depth,
                exported,
                is_test: after_test_attribute,
            });
            after_test_attribute = match child.kind() {
                "attribute_item" => after_test_attribute || self.marks_test(child),
                _ if is_comment(child) => after_test_attribute,
                _ => false,
            };
        }
    }

    /// Adds a function, constant or test. Nothing inside one is a symbol of its own, so its
    /// calls all count as its own. Returns whether the node was one.
    fn add_leaf(&mut self, visit: &Visit<'_>) -> bool {
        let node = visit.node;
        let named = |field| node.child_by_field_name(field);
        let (body, kind) = match node.kind() {
            "function_declaration" | "generator_function_declaration" => {
                (named("body"), SymbolKind::Function)
            }
            "function_item" if visit.is_test => (named("body"), SymbolKind::Test),
            "function_item" if visit.container.is_empty() => (named("body"), SymbolKind::Function),
            "function_item" | "method_definition" => (named("body"), SymbolKind::Method),
            "const_item" | "static_item" => (named("value"), SymbolKind::Constant),
            "variable_declarator" => match named("value") {
                Some(value) if matches!(value.kind(), "arrow_function" | "function_expression") => {
                    (value.child_by_field_name("body"), SymbolKind::Function)
                }
                value => (value, SymbolKind::Constant),
            },
            "call_expression" => {
                let Some(name) = self.test_name(node) else {
                    return false;
                };
                self.add_named(name, node, named("arguments"), SymbolKind::Test, false);
                return true;
            }
            _ => return false,
        };
        self.add(visit, body, kind);
        true
    }

    /// Adds the type that a node declares, if it does, and returns the container, the type depth
    /// and the visibility of what is inside the node.
    fn scope_inside(&mut self, visit: &Visit<'_>) -> (Rc<str>, usize, bool) {
        let node = visit.node;
        let mut type_depth = visit.type_depth;
        let named = |field| node.child_by_field_name(field);
        let name = match node.kind() {
            "class_declaration"
            | "abstract_class_declaration"
            | "interface_declaration"
            | "type_alias_declaration"
            | "enum_declaration"
            | "struct_item"
            | "enum_item"
            | "trait_item"
            | "type_item"
            | "union_item" => {
                let body = named("body").or_else(|| named("value"));
                if type_depth < MAX_TYPE_DEPTH {
                    self.add(visit, body, SymbolKind::Type);
                }
                type_depth += 1;
                named("name")
            }
            "impl_item" => named("type"),
            "mod_item" => named("name"),
            _ => None,
        };
        let exported = visit.exported || node.kind() == "export_statement" || is_public(node);
        let container = match name {
            Some(name) if visit.container.len() < MAX_CONTAINER_BYTES => {
                Rc::from(qualified(&visit.container, self.text(name)))
            }
            _ => Rc::clone(&visit.container),
        };
        (container, type_depth, exported)
    }

    /// Notes the lines of a comment or attribute, unless it shares them with code.
    fn add_notes(&mut self, node: Node<'_>) {
        // Some comments include their line break.
        let text = self.text(node).trim_end();
        let end = node.start_byte() + text.len();
        let (before, after) = self.around(node.start_byte(), end);
        let row = u32::try_from(node.start_position().row);
        let rows = u32::try_from(text.matches('\n').count());
        if let (true, true, Ok(row), Ok(rows)) =
            (before.trim().is_empty(), after.trim().is_empty(), row, rows)
        {
            self.found.notes.extend(row + 1..=row + 1 + rows);
        }
    }

    /// What is on the first line before `start`, and on the last line after `end`. Text that
    /// can't be read counts as code.
    fn around(&self, start: usize, end: usize) -> (&'a str, &'a str) {
        let is_break = |byte: &u8| *byte == b'\n';
        let before = self.text.get(..start).unwrap_or_default();
        let after = self.text.get(end..).unwrap_or_default();
        // All of a minified file can be on one line, so only the nearest part is looked at.
        let near = before.len().saturating_sub(MAX_AROUND);
        let line_start = match before[near..].iter().rposition(is_break) {
            Some(at) => Some(near + at + 1),
            None => (near == 0).then_some(0),
        };
        let mut nearest = after.iter().take(MAX_AROUND);
        let line_end = match nearest.position(is_break) {
            Some(at) => Some(at),
            None => (after.len() <= MAX_AROUND).then_some(after.len()),
        };
        let read = |bytes: Option<&'a [u8]>| {
            bytes
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .unwrap_or("?")
        };
        (
            read(line_start.and_then(|start| before.get(start..))),
            read(line_end.and_then(|end| after.get(..end))),
        )
    }

    fn comments_inside(&mut self, node: Node<'_>) {
        for comment in descendants(node)
            .into_iter()
            .filter(|node| is_comment(*node))
        {
            if let Some(lines) = lines(comment) {
                self.found
                    .comments
                    .push((lines, self.text(comment).to_owned()));
            }
        }
    }

    /// Whether a Rust attribute is `#[test]`, or one like `#[tokio::test]`.
    fn marks_test(&self, attribute: Node<'_>) -> bool {
        let text = self.text(attribute);
        let path = text
            .trim_start_matches("#[")
            .split(['(', ']', '='])
            .next()
            .unwrap_or_default();
        path.trim().rsplit("::").next() == Some("test")
    }

    /// The name of a test that a call such as `test("…", …)` or `it.effect("…", …)` declares.
    fn test_name(&self, call: Node<'_>) -> Option<String> {
        let function = self.text(call.child_by_field_name("function")?);
        if !matches!(function.split('.').next(), Some("test" | "it")) {
            return None;
        }
        let name = children(call.child_by_field_name("arguments")?)
            .into_iter()
            .next()
            .filter(|argument| matches!(argument.kind(), "string" | "template_string"))?;
        Some(cut(self.text(name).trim_matches(['"', '\'', '`'])).to_owned())
    }

    fn add(&mut self, visit: &Visit<'_>, body: Option<Node<'_>>, kind: SymbolKind) {
        if let Some(name) = visit.node.child_by_field_name("name") {
            let name = qualified(&visit.container, self.text(name));
            let exported = visit.exported || is_public(visit.node);
            self.add_named(name, visit.node, body, kind, exported);
        }
    }

    fn add_named(
        &mut self,
        name: String,
        node: Node<'_>,
        body: Option<Node<'_>>,
        kind: SymbolKind,
        exported: bool,
    ) {
        let Some(lines) = lines(node) else {
            return;
        };
        let body_range = body.map(|body| body.byte_range());
        let body_range = body_range.as_ref();
        let in_body = move |node: Node<'_>| {
            body_range.is_some_and(|range| range.contains(&node.start_byte()))
        };
        let nodes = descendants(node);
        let tokens = |wanted: bool| {
            nodes
                .iter()
                .filter(move |node| node.child_count() == 0 && in_body(**node) == wanted)
                .filter(|node| !is_comment(**node) && !is_optional_punctuation(**node))
                .map(|node| self.text(*node))
        };
        let own_name = node.child_by_field_name("name").map(|name| name.id());
        let (before, after) = self.around(node.start_byte(), node.end_byte());
        let symbol = Symbol {
            declaration: ContentDigest::of_fields(
                nodes
                    .iter()
                    .filter(|node| node.child_count() == 0 && !in_body(**node))
                    .filter(|node| !is_comment(**node) && !is_optional_punctuation(**node))
                    .filter(|node| Some(node.id()) != own_name)
                    .map(|node| self.text(*node)),
            ),
            starts_line: before.split_whitespace().all(is_declaration_word),
            ends_line: is_end_of_declaration(after),
            name,
            kind,
            exported,
            lines,
            signature: ContentDigest::of_fields(tokens(false)),
            body: ContentDigest::of_fields(tokens(true)),
            calls: nodes.iter().filter_map(|node| self.call(*node)).collect(),
            names: nodes
                .iter()
                .filter(|node| node.kind().ends_with("identifier"))
                .map(|node| self.text(*node).to_owned())
                .collect(),
            empty_catches: nodes
                .iter()
                .filter(|node| node.kind() == "catch_clause")
                .filter(|node| {
                    node.child_by_field_name("body")
                        .is_some_and(|body| children(body).into_iter().all(is_comment))
                })
                .filter_map(|node| Some(crate::symbols::lines(*node)?.start()))
                .collect(),
        };
        self.found.symbols.push(symbol);
    }

    /// The last name of what a node calls, if it is a call.
    fn call(&self, node: Node<'_>) -> Option<Call> {
        let callee = match node.kind() {
            "call_expression" => node.child_by_field_name("function")?,
            "new_expression" => node.child_by_field_name("constructor")?,
            "macro_invocation" => node.child_by_field_name("macro")?,
            _ => return None,
        };
        let name = match callee.kind() {
            "member_expression" => callee.child_by_field_name("property")?,
            "field_expression" => callee.child_by_field_name("field")?,
            "scoped_identifier" => callee.child_by_field_name("name")?,
            "generic_function" => {
                let function = callee.child_by_field_name("function")?;
                function
                    .child_by_field_name("name")
                    .or_else(|| function.child_by_field_name("field"))
                    .unwrap_or(function)
            }
            "identifier" => callee,
            _ => return None,
        };
        Some(Call {
            name: self.text(name).to_owned(),
            line: lines(name)?.start(),
        })
    }
}

/// Words that belong to a declaration, although the parser puts them outside of it.
fn is_declaration_word(word: &str) -> bool {
    matches!(
        word,
        "export" | "default" | "declare" | "const" | "let" | "var"
    )
}

/// Whether only the end of a declaration and a comment to the end of the line are in `text`.
fn is_end_of_declaration(text: &str) -> bool {
    let rest = text.trim_start_matches([';', ',', ' ', '\t', '\r']);
    rest.is_empty() || rest.starts_with("//")
}

/// Tokens that a formatter adds and removes.
fn is_optional_punctuation(node: Node<'_>) -> bool {
    matches!(node.kind(), ";" | ",")
}
