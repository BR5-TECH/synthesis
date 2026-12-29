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
            // MEM-FR-ZHQI: no request goes out for a check.
            SourceKind::Url => Probe::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factory::orchestrator::tests_fake::{flow_harness, FLOW};

    // MEM-FR-NSWJ, MEM-FR-LHNP: what each kind of source is now.
    #[test]
    fn each_kind_of_source_is_found_changes_and_goes() {
        let h = flow_harness();
        let hld = |text: &str| {
            let line = format!("# HLD\n\n### Capability\n\n- **FA-1 Export.** {text}\n");
            h.write("docs/HLD.md", &line);
        };
        hld("It exports.");
        h.write("a.md", "one");
        let roots = OwnedRoots::new(h.root(), h.machine_store());
        let probe = ProjectSources { app: h.handle(), roots };
        let of = |kind, name: &str| probe.probe(&Source { kind, reference: name.into() });
        let plan = std::fs::read_to_string(h.root().path().join(FLOW)).unwrap();
        let all = [
            (SourceKind::File, "a.md"),
            (SourceKind::HldFeature, "FA-1"),
            (SourceKind::PlanItem, "f1"),
        ];
        let before = all.map(|(kind, name)| of(kind, name));
        h.write("a.md", "two");
        hld("It exports each page.");
        let mut changed: serde_json::Value = serde_json::from_str(&plan).unwrap();
        for item in changed["items"].as_array_mut().unwrap() {
            item["name"] = serde_json::json!(format!("New {}", item["name"]));
        }
        h.write(FLOW, &changed.to_string());
        for ((kind, name), before) in all.into_iter().zip(before) {
            let now = of(kind, name);
            assert!(
                matches!((&before, &now), (Probe::Is(a), Probe::Is(b)) if a != b),
                "{name}: {before:?} {now:?}"
            );
            assert_eq!(of(kind, name), now, "{name} is the same at each look");
            assert_eq!(of(kind, "none"), Probe::Gone, "{kind:?}");
        }
        assert_eq!(of(SourceKind::Discussion, "none"), Probe::Gone);
        // MEM-FR-ZHQI.
        assert_eq!(of(SourceKind::Url, "https://example.com/a.md"), Probe::Unknown);
        assert_eq!(of(SourceKind::File, "../outside.md"), Probe::Gone);
        // A plan that can not be read says nothing about its items.
        h.write(FLOW, "{");
        assert_eq!(of(SourceKind::PlanItem, "f1"), Probe::Unknown);
    }
}
