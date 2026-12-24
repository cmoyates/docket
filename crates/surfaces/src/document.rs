//! The component catalog.

use docket_domain::id::ProviderRef;
use docket_domain::text::BoundedText;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The catalog this build draws.
pub const CATALOG_VERSION: CatalogVersion = CatalogVersion::V1;

/// The catalogs that exist. A document made for another one is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum CatalogVersion {
    #[serde(rename = "1")]
    V1,
}

/// A short text: a column, a button, a metric.
pub type Label = BoundedText<120>;
/// A paragraph.
pub type SurfaceText = BoundedText<1000>;

/// One panel: components in a flat list that refer to each other by identifier.
///
/// `E` and `F` name evidence and findings. A provider's document uses its own references; a bound
/// one uses Docket's identifiers (see [`crate::bind`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SurfaceDocument<E = ProviderRef, F = ProviderRef> {
    pub catalog_version: CatalogVersion,
    pub title: Label,
    /// The component to draw first.
    pub root: ProviderRef,
    #[schemars(length(min = 1, max = 200))]
    pub components: Vec<ComponentNode<E, F>>,
}

impl<E, F> SurfaceDocument<E, F> {
    pub fn component(&self, id: &ProviderRef) -> Option<&Component<E, F>> {
        self.components
            .iter()
            .find(|node| node.id == *id)
            .map(|node| &node.component)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ComponentNode<E = ProviderRef, F = ProviderRef> {
    pub id: ProviderRef,
    pub component: Component<E, F>,
}

/// Everything a panel can show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Component<E = ProviderRef, F = ProviderRef> {
    Heading {
        text: Label,
    },
    Paragraph {
        text: SurfaceText,
    },
    /// The place a piece of evidence points at, as a link.
    CodeReference {
        evidence: E,
    },
    /// How well a piece of evidence matched, by Docket's own check.
    EvidenceBadge {
        evidence: E,
    },
    Metric {
        label: Label,
        value: Label,
    },
    Stack {
        children: Vec<ProviderRef>,
    },
    Row {
        children: Vec<ProviderRef>,
    },
    Section {
        title: Label,
        children: Vec<ProviderRef>,
    },
    Tabs {
        tabs: Vec<Tab>,
    },
    /// Findings, drawn from Docket's records: a panel can't restate their severity.
    FindingList {
        findings: Vec<F>,
    },
    /// The lines a piece of evidence points at, read from the snapshot.
    DiffExcerpt {
        evidence: E,
    },
    StatusList {
        items: Vec<StatusItem<E>>,
    },
    /// Which behaviours the test code covers, by reading it. It is not a test result.
    TestMatrix {
        columns: Vec<Label>,
        rows: Vec<MatrixRow<E>>,
    },
    Action {
        label: Label,
        action: Action<E, F>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Tab {
    pub label: Label,
    pub child: ProviderRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StatusItem<E = ProviderRef> {
    pub label: Label,
    pub status: ItemStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<E>,
}

/// What the provider suggests about an item. None of these words says "verified".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ItemStatus {
    LooksFine,
    Attention,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MatrixRow<E = ProviderRef> {
    pub label: Label,
    /// One for each column.
    pub cells: Vec<MatrixCell<E>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MatrixCell<E = ProviderRef> {
    pub status: CoverageStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<E>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CoverageStatus {
    /// A test for it is there.
    TestPresent,
    /// A test for it was there and the change removed it.
    TestRemoved,
    /// No test for it was found.
    NoTestFound,
    NotApplicable,
}

/// What a button can do. All of it moves around in Docket; nothing decides, writes or publishes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "name",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action<E = ProviderRef, F = ProviderRef> {
    NavigateToEvidence { evidence: E },
    OpenFinding { finding: F },
}
