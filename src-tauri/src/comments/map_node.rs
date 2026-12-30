//! CMS-FR-SJTY: the references to the nodes of the Map.

use serde::{Deserialize, Serialize};

/// MPR-FR-CEKS: the lens of the Map that a node belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapLens {
    Delivery,
    Specifications,
}

impl MapLens {
    /// The lens as the wire spells it.
    pub fn as_str(self) -> &'static str {
        match self {
            MapLens::Delivery => "delivery",
            MapLens::Specifications => "specifications",
        }
    }
}

/// MPR-FR-CEKS: what kind of node a node reference names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapNodeKind {
    Item,
    Milestone,
    Index,
    Spec,
}

impl MapNodeKind {
    /// The kind as the wire spells it.
    pub fn as_str(self) -> &'static str {
        match self {
            MapNodeKind::Item => "item",
            MapNodeKind::Milestone => "milestone",
            MapNodeKind::Index => "index",
            MapNodeKind::Spec => "spec",
        }
    }
}

/// CMS-FR-SJTY / MPR-FR-CEKS: a reference to one node of the Map.
///
/// Two references name the same node when `lens`, `kind`, and `id` are equal.
/// `label` is the name shown to the author and takes no part in the match.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapNodeRef {
    pub lens: MapLens,
    pub kind: MapNodeKind,
    pub id: String,
    pub label: String,
}

impl MapNodeRef {
    /// MPR-FR-MYLA: whether two references name the same node.
    pub fn names_same_node(&self, other: &MapNodeRef) -> bool {
        self.lens == other.lens && self.kind == other.kind && self.id == other.id
    }
}
