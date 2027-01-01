//! The link of a plan item (`HLI-hld-index.md` HLI-FR-RIGY, HLI-FR-EKPW). It
//! joins the link lines of the item with the references to it in the HLD. Each
//! reader of the links of an item calls it. Pure.

use std::collections::HashMap;

use crate::flow_delivery::ItemDeliveryState;
use crate::flow_validation::model::{FlowDocument, Hierarchy, Kind};

use super::HldIndex;

/// The link of one item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemLinks {
    /// The names of the parts that the item links.
    pub linked: Vec<String>,
    /// Each name of a link line that matches no part.
    pub unknown: Vec<String>,
    /// Whether a link line or the HLD gives the item a link.
    pub has_link: bool,
}

pub struct Linker<'a> {
    index: &'a HldIndex,
    hierarchy: Hierarchy<'a>,
    states: HashMap<&'a str, &'a ItemDeliveryState>,
}

impl<'a> Linker<'a> {
    pub fn new(
        index: &'a HldIndex,
        document: &'a FlowDocument,
        states: &'a [ItemDeliveryState],
    ) -> Self {
        Linker {
            index,
            hierarchy: Hierarchy::new(&document.items),
            states: states.iter().map(|s| (s.item_id.as_str(), s)).collect(),
        }
    }

    /// The link of `item_id`. A task or a defect with no link line and no
    /// reference of its own takes both kinds of link from its nearest feature
    /// ancestor.
    pub fn of(&self, item_id: &str) -> ItemLinks {
        let state = self.states.get(item_id);
        let entries = state.map_or(&[][..], |s| s.hld.as_slice());
        // FDL-FR-LKBF: inherited entries are the link lines of the feature.
        let own = !entries.is_empty() && !state.is_some_and(|s| s.hld_inherited);
        let named = self.named(item_id);
        if own || !named.is_empty() {
            return self.join(if own { entries } else { &[] }, named);
        }
        let leaf = matches!(self.hierarchy.kind(item_id), Some(Kind::Task | Kind::Defect));
        let feature = leaf.then(|| {
            self.hierarchy
                .ancestors(item_id)
                .into_iter()
                .find(|id| self.hierarchy.kind(id) == Some(Kind::Feature))
        });
        let named = feature.flatten().map(|id| self.named(id)).unwrap_or_default();
        self.join(entries, named)
    }

    /// HLI-FR-EKPW: the parts whose text names the item or its issue.
    fn named(&self, item_id: &str) -> Vec<String> {
        let issue = self.states.get(item_id).and_then(|s| s.issue.as_ref());
        self.index.named(item_id, issue)
    }

    fn join(&self, entries: &[String], named: Vec<String>) -> ItemLinks {
        let (mut linked, unknown) = self.index.cited(entries);
        let has_link = !entries.is_empty() || !named.is_empty();
        for name in named {
            if !linked.contains(&name) {
                linked.push(name);
            }
        }
        ItemLinks { linked, unknown, has_link }
    }
}
