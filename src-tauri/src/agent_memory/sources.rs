//! The `SourceProbe` of a project (MEM-FR-NSWJ): its files, the features of its
//! HLD, the items of its plan, and its discussions. It uses no network.

use tauri::{AppHandle, Runtime};

use super::model::{Source, SourceKind};
use super::ports::{Probe, SourceProbe};
use crate::agent_conversations::OwnedRoots;
use crate::map_plan::fingerprint_of;

/// The probe where no project is open: nothing is known about any source.
pub struct NoSources;

impl SourceProbe for NoSources {
    fn probe(&self, _: &Source) -> Probe {
        Probe::Unknown
    }
}

pub struct ProjectSources<R: Runtime> {
    pub app: AppHandle<R>,
    pub roots: OwnedRoots,
}

impl<R: Runtime> ProjectSources<R> {
    fn file(&self, path: &str) -> Probe {
        let root = &self.roots.worktree;
        match root.is_file(path) {
            true => root.read_bytes(path).map_or(Probe::Unknown, |b| Probe::Is(fingerprint_of(&b))),
            false => Probe::Gone,
        }
    }

    fn hld_feature(&self, id: &str) -> Probe {
        let root = &self.roots.worktree;
        let Ok(record) = crate::factory::settings::read_record(root) else {
            return Probe::Unknown;
        };
        let (index, unreadable) = crate::factory::hld::index::read_index(root, &record);
        match index.feature(id) {
            Some((_, feature)) => Probe::Is(feature.text_hash.clone()),
            None if unreadable.is_empty() => Probe::Gone,
            None => Probe::Unknown,
        }
    }

    fn plan_item(&self, id: &str) -> Probe {
        let root = &self.roots.worktree;
        let document = match crate::delivery::source::resolve_local(root) {
            Ok((_, crate::delivery::source::Resolved::File { flow_id })) => {
                crate::delivery::source::publish::read_valid_flow(root, &flow_id).ok()
            }
            _ => crate::delivery::github::cached_delivery_plan(&self.app, root)
                .map(|plan| plan.document),
        };
        let Some(document) = document else { return Probe::Unknown };
        // An agent knows an issue by its number, with or without the sign.
        let number = id.trim_start_matches('#');
        let item = document
            .items
            .iter()
            .find(|item| item.id == id || item.id.rsplit(['/', '#', '-']).next() == Some(number));
        match item {
            Some(item) => {
                let text = format!("{}\n{}", item.name, item.description.as_deref().unwrap_or(""));
                Probe::Is(fingerprint_of(text.as_bytes()))
            }
            None => Probe::Gone,
        }
    }

    /// A discussion only grows, so the text that an entry rests on stays.
    fn discussion(&self, id: &str) -> Probe {
        let found =
            crate::comments::read_discussion_by_id(&self.roots.store, &self.roots.worktree, id);
        found.map_or(Probe::Gone, |_| Probe::Is(String::new()))
    }
}

impl<R: Runtime> SourceProbe for ProjectSources<R> {
    fn probe(&self, source: &Source) -> Probe {
        let of = source.reference.trim();
        match source.kind {
            SourceKind::File => self.file(of),
            SourceKind::HldFeature => self.hld_feature(of),
            SourceKind::PlanItem => self.plan_item(of),
            SourceKind::Discussion => self.discussion(of),
        }
    }
}
