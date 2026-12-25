//! What the author needs of a cloud host, and the first need of a project
//! (CLH-FR-CRYV, CLH-FR-RACB).

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::store::HostsData;
use crate::compute::provider::CpuKind;
use crate::compute::registry::ProviderRecord;
use crate::devcontainer::config;
use crate::fs::RootFs;
use crate::project_settings::agent_environment::load_agent_environment_from;

/// CLH-FR-CRYV.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Need {
    pub cpus: u32,
    pub memory_gb: u32,
    pub disk_gb: u32,
    /// One of the areas of MSZ-FR-ZDER.
    pub area: String,
    /// As Docker names it: `amd64` or `arm64`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub architecture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<CpuKind>,
}

/// CLH-FR-RACB: where the first need comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedSource {
    Last,
    DevContainer,
    Laptop,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FirstNeed {
    pub need: Need,
    pub source: NeedSource,
}

/// The size of a computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Computer {
    pub cpus: u32,
    pub memory_gb: u32,
    pub used_disk_gb: u32,
}

impl Computer {
    /// This laptop.
    pub fn this() -> Self {
        let host = crate::isolation::read_host();
        let home = dirs::home_dir().unwrap_or_else(|| "/".into());
        let used = crate::fs::probe_volume_used(&home).unwrap_or(DEFAULT_USED);
        Self {
            cpus: host.logical_cpus,
            memory_gb: host.total_memory_gib,
            used_disk_gb: u32::try_from(used.div_ceil(GB)).unwrap_or(u32::MAX),
        }
    }
}

const GB: u64 = 1_000_000_000;
/// Where the system does not say how much of the disk is used.
const DEFAULT_USED: u64 = 100 * GB;
/// A smaller disk does not hold the system, Docker, and a repository.
const LEAST_DISK_GB: u32 = 20;
const DEFAULT_AREA: &str = "europe";

/// A size of the dev container specification, such as `8gb`, in whole GB.
fn size_gb(text: &str) -> Option<u32> {
    let text = text.trim().to_ascii_lowercase();
    let at = text.find(|c: char| !c.is_ascii_digit())?;
    let (number, unit) = text.split_at(at);
    let number: u64 = number.parse().ok()?;
    let gb = match unit.trim() {
        "tb" => number.checked_mul(1024)?,
        "gb" => number,
        "mb" => number.div_ceil(1024),
        "kb" => number.div_ceil(1024 * 1024),
        _ => return None,
    };
    u32::try_from(gb).ok().filter(|gb| *gb > 0)
}

/// What `hostRequirements` asks for: the processors, the memory, and the disk.
type Asked = (Option<u32>, Option<u32>, Option<u32>);

fn requirements(config: &Map<String, Value>) -> Option<Asked> {
    let asked = config.get("hostRequirements")?.as_object()?;
    let cpus = asked.get("cpus").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    let size = |name: &str| asked.get(name).and_then(Value::as_str).and_then(size_gb);
    let found = (cpus.filter(|n| *n > 0), size("memory"), size("storage"));
    (found != (None, None, None)).then_some(found)
}

/// The dev container that the project uses, else the first one that asks for
/// something.
fn of_dev_container(project: &Path) -> Option<Asked> {
    let access = crate::fs::FsAccess::builder().allow_root(project).build().ok()?;
    let root = RootFs::new(project.to_path_buf(), std::sync::Arc::new(access));
    let chosen = load_agent_environment_from(&root).devcontainer_config;
    let configs = chosen.into_iter().chain(config::list_configs(&root));
    configs
        .filter_map(|relative| config::validate_config_path(&root, &relative).ok())
        .filter_map(|path| config::parse_config(&root.read_text(path).ok()?).ok())
        .find_map(|config| requirements(&config))
}

/// The area of the first provider that makes VMs.
fn first_area(providers: &[ProviderRecord]) -> String {
    let area = |p: &ProviderRecord| p.kind.facts()?.area_of(&p.location);
    providers.iter().find_map(area).unwrap_or(DEFAULT_AREA).to_string()
}

/// CLH-FR-RACB. `project` is the id of the project, which is a path only for a
/// project of this computer. What a dev container does not say comes from the
/// laptop.
pub fn suggest(
    data: &HostsData,
    providers: &[ProviderRecord],
    project: Option<&str>,
    laptop: Computer,
) -> FirstNeed {
    if let Some(need) = project.and_then(|project| data.needs.get(project)) {
        return FirstNeed { need: need.clone(), source: NeedSource::Last };
    }
    let here = project.filter(|id| !id.contains("://")).map(Path::new);
    let asked = here.filter(|path| path.is_absolute()).and_then(of_dev_container);
    let source = if asked.is_some() { NeedSource::DevContainer } else { NeedSource::Laptop };
    let (cpus, memory, disk) = asked.unwrap_or_default();
    let need = Need {
        cpus: cpus.unwrap_or(laptop.cpus).max(1),
        memory_gb: memory.unwrap_or(laptop.memory_gb).max(1),
        disk_gb: disk.unwrap_or(laptop.used_disk_gb).max(LEAST_DISK_GB),
        area: first_area(providers),
        ..Default::default()
    };
    FirstNeed { need, source }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute::registry::ProviderKind;

    const LAPTOP: Computer = Computer { cpus: 10, memory_gb: 36, used_disk_gb: 240 };

    // CLH-FR-RACB, CLH-FR-CRYV: the last need of the project, then its dev
    // container, then the laptop, and the name of the source.
    #[test]
    fn the_first_need_comes_from_the_nearest_source() {
        let folder = tempfile::tempdir().unwrap();
        let project = folder.path().canonicalize().unwrap();
        let id = project.to_string_lossy().into_owned();
        let file = project.join(".devcontainer.json");
        let provider = ProviderRecord {
            kind: ProviderKind::Hetzner,
            location: "ash".to_string(),
            ..Default::default()
        };
        let first = |data: &HostsData, project: Option<&str>| {
            let found = suggest(data, std::slice::from_ref(&provider), project, LAPTOP);
            let Need { cpus, memory_gb, disk_gb, area, .. } = found.need;
            assert_eq!(area, "north_america");
            (found.source, cpus, memory_gb, disk_gb)
        };
        let none = HostsData::default();
        let laptop = (NeedSource::Laptop, 10, 36, 240);
        for (name, config, expected) in [
            ("no dev container", None, laptop),
            (
                "all of it",
                Some(
                    r#"{ "hostRequirements": { "cpus": 4, "memory": "8gb", "storage": "1tb" }, }"#,
                ),
                (NeedSource::DevContainer, 4, 8, 1024),
            ),
            (
                "a part, in small units",
                Some(r#"{ "hostRequirements": { "memory": "6144mb" } }"#),
                (NeedSource::DevContainer, 10, 6, 240),
            ),
            (
                "nothing that is usable",
                Some(r#"{ "hostRequirements": { "memory": "8" } }"#),
                laptop,
            ),
            ("damaged", Some("{"), laptop),
        ] {
            match config {
                Some(text) => std::fs::write(&file, text).unwrap(),
                None => assert!(!file.exists()),
            }
            assert_eq!(first(&none, Some(&id)), expected, "{name}");
        }
        assert_eq!(first(&none, None), laptop);
        assert_eq!(first(&none, Some("remote://ab/work/widgets")), laptop);
        let need = Need {
            cpus: 2,
            memory_gb: 4,
            disk_gb: 40,
            area: "north_america".into(),
            ..Default::default()
        };
        let data = HostsData { needs: [(id.clone(), need)].into(), ..Default::default() };
        assert_eq!(first(&data, Some(&id)), (NeedSource::Last, 2, 4, 40));
        assert_eq!(first(&data, None), laptop);
    }
}
