//! Checks a document against the catalog's limits and turns its references into real identifiers.

use std::collections::BTreeMap;

use docket_domain::id::{EvidenceId, FindingId, ProviderRef};

use crate::document::{
    Action, Component, ComponentNode, MatrixCell, MatrixRow, StatusItem, SurfaceDocument,
};

pub const MAX_DOCUMENT_BYTES: usize = 64 * 1024;
pub const MAX_COMPONENTS: usize = 200;
/// The deepest nesting, the root being 1.
pub const MAX_DEPTH: usize = 8;
/// The most evidence and finding references in one document.
pub const MAX_REFERENCES: usize = 200;
const MAX_CHILDREN: usize = 50;
const MAX_COLUMNS: usize = 8;
const MAX_ROWS: usize = 50;

/// Why a document was refused. The message is for the reviewer, who sees it in the panel's place.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SurfaceError {
    #[error("the panel is larger than {MAX_DOCUMENT_BYTES} bytes")]
    TooLarge,
    #[error("the panel uses a component, property or value that isn't in the catalog")]
    NotInCatalog,
    #[error("the panel has more than {MAX_COMPONENTS} components")]
    TooManyComponents,
    #[error("the panel nests deeper than {MAX_DEPTH} levels")]
    TooDeep,
    #[error("the panel has more than {MAX_REFERENCES} references")]
    TooManyReferences,
    #[error("a list or table in the panel is empty, too long, or has rows of uneven length")]
    BadShape,
    #[error("two components share the identifier {0}")]
    DuplicateComponent(ProviderRef),
    #[error("the panel refers to a component that isn't there: {0}")]
    MissingComponent(ProviderRef),
    #[error("the component {0} is used twice, or inside itself")]
    ReusedComponent(ProviderRef),
    #[error("the component {0} is never shown")]
    UnusedComponent(ProviderRef),
    #[error("the panel cites evidence that Docket didn't accept: {0}")]
    UnknownEvidence(ProviderRef),
    #[error("the panel shows a finding that Docket didn't accept: {0}")]
    UnknownFinding(ProviderRef),
}

/// Decodes and checks a provider's document.
pub fn parse(document: &serde_json::Value) -> Result<SurfaceDocument, SurfaceError> {
    if document.to_string().len() > MAX_DOCUMENT_BYTES {
        return Err(SurfaceError::TooLarge);
    }
    let document: SurfaceDocument =
        serde_json::from_value(document.clone()).map_err(|_| SurfaceError::NotInCatalog)?;
    validate(&document)?;
    Ok(document)
}

fn validate(document: &SurfaceDocument) -> Result<(), SurfaceError> {
    if document.components.len() > MAX_COMPONENTS {
        return Err(SurfaceError::TooManyComponents);
    }
    let mut unvisited = BTreeMap::new();
    for ComponentNode { id, component } in &document.components {
        check_shape(component)?;
        if unvisited.insert(id, component).is_some() {
            return Err(SurfaceError::DuplicateComponent(id.clone()));
        }
    }
    let references: usize = document
        .components
        .iter()
        .map(|node| reference_count(&node.component))
        .sum();
    if references > MAX_REFERENCES {
        return Err(SurfaceError::TooManyReferences);
    }
    // Every component is taken out the first time it is reached, so a second visit, and with it
    // any cycle, is an error.
    let mut pending = vec![(&document.root, 1)];
    while let Some((id, depth)) = pending.pop() {
        if depth > MAX_DEPTH {
            return Err(SurfaceError::TooDeep);
        }
        let Some(component) = unvisited.remove(id) else {
            return Err(if document.component(id).is_some() {
                SurfaceError::ReusedComponent(id.clone())
            } else {
                SurfaceError::MissingComponent(id.clone())
            });
        };
        pending.extend(
            children(component)
                .into_iter()
                .map(|child| (child, depth + 1)),
        );
    }
    match unvisited.into_keys().next() {
        Some(id) => Err(SurfaceError::UnusedComponent(id.clone())),
        None => Ok(()),
    }
}

fn children<E, F>(component: &Component<E, F>) -> Vec<&ProviderRef> {
    match component {
        Component::Stack { children }
        | Component::Row { children }
        | Component::Section { children, .. } => children.iter().collect(),
        Component::Tabs { tabs } => tabs.iter().map(|tab| &tab.child).collect(),
        _ => Vec::new(),
    }
}

fn check_shape(component: &Component) -> Result<(), SurfaceError> {
    let fits = |count: usize, limit: usize| (1..=limit).contains(&count);
    let well_formed = match component {
        Component::Stack { children }
        | Component::Row { children }
        | Component::Section { children, .. } => fits(children.len(), MAX_CHILDREN),
        Component::Tabs { tabs } => fits(tabs.len(), MAX_COLUMNS),
        Component::FindingList { findings } => fits(findings.len(), MAX_CHILDREN),
        Component::StatusList { items } => fits(items.len(), MAX_CHILDREN),
        Component::TestMatrix { columns, rows } => {
            fits(columns.len(), MAX_COLUMNS)
                && fits(rows.len(), MAX_ROWS)
                && rows.iter().all(|row| row.cells.len() == columns.len())
        }
        _ => true,
    };
    if well_formed {
        Ok(())
    } else {
        Err(SurfaceError::BadShape)
    }
}

fn reference_count(component: &Component) -> usize {
    match component {
        Component::CodeReference { .. }
        | Component::EvidenceBadge { .. }
        | Component::DiffExcerpt { .. }
        | Component::Action { .. } => 1,
        Component::FindingList { findings } => findings.len(),
        Component::StatusList { items } => {
            items.iter().filter(|item| item.evidence.is_some()).count()
        }
        Component::TestMatrix { rows, .. } => rows
            .iter()
            .flat_map(|row| &row.cells)
            .filter(|cell| cell.evidence.is_some())
            .count(),
        _ => 0,
    }
}

/// Replaces the provider's references with the evidence and findings Docket accepted from it.
/// A panel that cites anything else is refused whole.
pub fn bind(
    document: SurfaceDocument,
    evidence: &BTreeMap<ProviderRef, EvidenceId>,
    findings: &BTreeMap<ProviderRef, FindingId>,
) -> Result<SurfaceDocument<EvidenceId, FindingId>, SurfaceError> {
    let evidence = |reference: ProviderRef| {
        evidence
            .get(&reference)
            .cloned()
            .ok_or(SurfaceError::UnknownEvidence(reference))
    };
    let finding = |reference: ProviderRef| {
        findings
            .get(&reference)
            .cloned()
            .ok_or(SurfaceError::UnknownFinding(reference))
    };
    let bind_component = |component| {
        Ok(match component {
            Component::Heading { text } => Component::Heading { text },
            Component::Paragraph { text } => Component::Paragraph { text },
            Component::CodeReference { evidence: id } => Component::CodeReference {
                evidence: evidence(id)?,
            },
            Component::EvidenceBadge { evidence: id } => Component::EvidenceBadge {
                evidence: evidence(id)?,
            },
            Component::Metric { label, value } => Component::Metric { label, value },
            Component::Stack { children } => Component::Stack { children },
            Component::Row { children } => Component::Row { children },
            Component::Section { title, children } => Component::Section { title, children },
            Component::Tabs { tabs } => Component::Tabs { tabs },
            Component::FindingList { findings } => Component::FindingList {
                findings: findings
                    .into_iter()
                    .map(finding)
                    .collect::<Result<_, _>>()?,
            },
            Component::DiffExcerpt { evidence: id } => Component::DiffExcerpt {
                evidence: evidence(id)?,
            },
            Component::StatusList { items } => Component::StatusList {
                items: items
                    .into_iter()
                    .map(|item| {
                        Ok(StatusItem {
                            label: item.label,
                            status: item.status,
                            evidence: item.evidence.map(evidence).transpose()?,
                        })
                    })
                    .collect::<Result<_, _>>()?,
            },
            Component::TestMatrix { columns, rows } => Component::TestMatrix {
                columns,
                rows: rows
                    .into_iter()
                    .map(|row| {
                        Ok(MatrixRow {
                            label: row.label,
                            cells: row
                                .cells
                                .into_iter()
                                .map(|cell| {
                                    Ok(MatrixCell {
                                        status: cell.status,
                                        evidence: cell.evidence.map(evidence).transpose()?,
                                    })
                                })
                                .collect::<Result<_, _>>()?,
                        })
                    })
                    .collect::<Result<_, _>>()?,
            },
            Component::Action { label, action } => Component::Action {
                label,
                action: match action {
                    Action::NavigateToEvidence { evidence: id } => Action::NavigateToEvidence {
                        evidence: evidence(id)?,
                    },
                    Action::OpenFinding { finding: id } => Action::OpenFinding {
                        finding: finding(id)?,
                    },
                },
            },
        })
    };
    Ok(SurfaceDocument {
        catalog_version: document.catalog_version,
        title: document.title,
        root: document.root,
        components: document
            .components
            .into_iter()
            .map(|node| {
                Ok(ComponentNode {
                    id: node.id,
                    component: bind_component(node.component)?,
                })
            })
            .collect::<Result<_, _>>()?,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use docket_domain::id::ProviderRef;
    use proptest::prelude::*;
    use serde_json::{Value, json};

    use super::{MAX_COMPONENTS, MAX_DEPTH, SurfaceError, bind, parse};

    fn document(components: &Value) -> Value {
        json!({ "catalogVersion": "1", "title": "Panel", "root": "root", "components": components })
    }

    fn reference(name: &str) -> ProviderRef {
        ProviderRef::new(name).expect("valid")
    }

    fn error(components: &Value) -> SurfaceError {
        parse(&document(components)).expect_err("refused")
    }

    #[test]
    fn accepts_a_small_panel() {
        let panel = document(&json!([
            { "id": "root", "component": { "type": "stack", "children": ["title", "matrix"] } },
            { "id": "title", "component": { "type": "heading", "text": "Tests" } },
            { "id": "matrix", "component": {
                "type": "test-matrix",
                "columns": ["Owner", "Someone else"],
                "rows": [{ "label": "update", "cells": [
                    { "status": "test-present" }, { "status": "no-test-found" }
                ] }]
            } },
        ]));
        assert_eq!(parse(&panel).expect("valid").components.len(), 3);
    }

    #[test]
    fn code_markup_addresses_and_unknown_props_have_no_place() {
        for component in [
            json!({ "type": "script", "source": "alert(1)" }),
            json!({ "type": "html", "html": "<b>" }),
            json!({ "type": "heading", "text": "x", "onClick": "rm -rf" }),
            json!({ "type": "heading", "text": "x", "color": "red" }),
            json!({ "type": "action", "label": "x", "action": { "name": "open-url", "url": "https://evil.example" } }),
            json!({ "type": "action", "label": "x", "action": { "name": "run-command", "command": "id" } }),
            json!({ "type": "action", "label": "x", "action": { "name": "set-disposition", "finding": "f", "disposition": "rejected" } }),
        ] {
            assert_eq!(
                error(&json!([{ "id": "root", "component": component }])),
                SurfaceError::NotInCatalog
            );
        }
    }

    #[test]
    fn refuses_graphs_that_are_not_trees() {
        let stack = |id: &str, children: &[&str]| json!({ "id": id, "component": { "type": "stack", "children": children } });
        let leaf = |id: &str| json!({ "id": id, "component": { "type": "heading", "text": "x" } });
        assert_eq!(
            error(&json!([stack("root", &["a"]), stack("a", &["root"])])),
            SurfaceError::ReusedComponent(reference("root"))
        );
        assert_eq!(
            error(&json!([stack("root", &["a", "a"]), leaf("a")])),
            SurfaceError::ReusedComponent(reference("a"))
        );
        assert_eq!(
            error(&json!([stack("root", &["gone"])])),
            SurfaceError::MissingComponent(reference("gone"))
        );
        assert_eq!(
            error(&json!([leaf("root"), leaf("spare")])),
            SurfaceError::UnusedComponent(reference("spare"))
        );
        assert_eq!(
            error(&json!([leaf("root"), leaf("root")])),
            SurfaceError::DuplicateComponent(reference("root"))
        );
    }

    #[test]
    fn enforces_every_size_limit() {
        let mut deep =
            vec![json!({ "id": "root", "component": { "type": "stack", "children": ["n1"] } })];
        for level in 1..=MAX_DEPTH {
            deep.push(json!({ "id": format!("n{level}"), "component": {
                "type": "stack", "children": [format!("n{}", level + 1)] } }));
        }
        assert_eq!(error(&json!(deep)), SurfaceError::TooDeep);

        let many: Vec<Value> = (0..=MAX_COMPONENTS)
            .map(|index| json!({ "id": format!("c{index}"), "component": { "type": "heading", "text": "x" } }))
            .collect();
        assert_eq!(error(&json!(many)), SurfaceError::TooManyComponents);

        let uneven = json!([{ "id": "root", "component": { "type": "test-matrix",
            "columns": ["a", "b"], "rows": [{ "label": "r", "cells": [{ "status": "test-present" }] }] } }]);
        assert_eq!(error(&uneven), SurfaceError::BadShape);

        let huge = json!([{ "id": "root", "component": { "type": "paragraph", "text": "x".repeat(70_000) } }]);
        assert_eq!(error(&huge), SurfaceError::TooLarge);
    }

    #[test]
    fn a_panel_may_cite_only_what_docket_accepted() {
        let panel = parse(&document(&json!([
            { "id": "root", "component": { "type": "code-reference", "evidence": "invented" } }
        ])))
        .expect("well formed");
        assert_eq!(
            bind(panel, &BTreeMap::new(), &BTreeMap::new()),
            Err(SurfaceError::UnknownEvidence(reference("invented")))
        );
    }

    proptest! {
        /// Whatever the links between components, checking ends, and an accepted panel is a tree.
        #[test]
        fn prop_validation_terminates_on_any_graph(
            links in proptest::collection::vec(proptest::collection::vec(0..12_usize, 1..4), 1..12)
        ) {
            let components: Vec<Value> = links
                .iter()
                .enumerate()
                .map(|(index, children)| json!({
                    "id": if index == 0 { "root".to_owned() } else { format!("n{index}") },
                    "component": { "type": "stack", "children":
                        children.iter().map(|child| format!("n{child}")).collect::<Vec<_>>() },
                }))
                .collect();
            // Every stack has a child, so a finite tree is impossible.
            prop_assert!(parse(&document(&json!(components))).is_err());
        }
    }
}
