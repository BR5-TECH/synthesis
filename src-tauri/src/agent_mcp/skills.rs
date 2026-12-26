//! The skills of a connection grant, over the MCP skills extension
//! (AME-FR-OLKK, AME-FR-VFTI, AME-FR-VHJG, AME-FR-AQXQ, AME-FR-VQOU,
//! AME-FR-QADE).

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use rmcp::model::{Resource, Skill, SkillFrontmatter, SkillResource, SkillResources};
use tauri::{AppHandle, Runtime};

use crate::fs::{EntryKind, RootFs};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};
use crate::skills::{builtin, Ecosystem, SkillDescriptor, SkillFilter, SKILL_FILE};

/// AME-FR-VQOU: the limits of the extension for one skill.
const MAX_FILES: usize = 512;
const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// The characters that stand as they are in a segment of a skill URI.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

/// One file of a skill: its path in the folder of the skill, and its bytes.
type SkillFile = (String, Vec<u8>);

/// What the skill methods of a grant read.
pub trait SkillSource: Send + Sync {
    /// `skills/list`, in the order of the registry.
    fn list(&self) -> Vec<Skill>;
    /// `skills/get`. `None` where no served skill has the URI.
    fn get(&self, uri: &str) -> Option<Skill>;
    /// `resources/read`: the bytes of one file of a served skill.
    fn read(&self, uri: &str) -> Option<Vec<u8>>;
}

/// AME-FR-VFTI: the built-in skills, and the synthesis skills of the project
/// that the call runs in. With the project closed, the built-in skills alone.
pub struct ProjectSkills<R: Runtime> {
    pub app: AppHandle<R>,
}

/// The filter of an external agent: no project skill of an ecosystem folder.
pub fn external_filter() -> SkillFilter {
    SkillFilter::empty()
}

impl<R: Runtime> ProjectSkills<R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    fn root(&self) -> Option<RootFs> {
        crate::tools::require_open_project(&self.app).ok()?.root_fs()
    }

    fn descriptors(&self) -> Vec<SkillDescriptor> {
        let mut skills = builtin::enumerate_builtin().0;
        // DSL-FR-YLQL: a surface skill is for the agents of the application.
        skills.retain(|skill| skill.surface.is_none());
        if let Ok(indexer) = crate::tools::require_open_project(&self.app) {
            let synthesis = crate::skills::list_skills(&indexer, &external_filter())
                .into_iter()
                .filter(|skill| skill.ecosystem == Ecosystem::Synthesis);
            skills.extend(synthesis);
        }
        skills
    }

    /// The skill whose folder holds a URI.
    fn holder_of(&self, uri: &str) -> Option<SkillDescriptor> {
        let mut skills = self.descriptors().into_iter();
        skills.find(|skill| uri.starts_with(&format!("{}/", folder_uri(skill))))
    }
}

impl<R: Runtime> SkillSource for ProjectSkills<R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    fn list(&self) -> Vec<Skill> {
        let root = self.root();
        self.descriptors()
            .iter()
            .filter_map(|descriptor| {
                let served =
                    files_of(root.as_ref(), descriptor).and_then(|files| entry(descriptor, &files));
                served
                    .map_err(|reason| {
                        logging::log_warn(
                            &self.app,
                            &BUFFER,
                            &[Domain::Ai, Domain::Backend],
                            "a skill is not served to external agents",
                            log_fields! { "folder" => &descriptor.folder_name, "reason" => reason },
                        );
                    })
                    .ok()
            })
            .collect()
    }

    fn get(&self, uri: &str) -> Option<Skill> {
        let descriptor = self.holder_of(uri)?;
        let files = files_of(self.root().as_ref(), &descriptor).ok()?;
        entry(&descriptor, &files).ok().filter(|skill| skill.uri == uri)
    }

    /// AME-FR-QADE. It reads the one file, and the `SKILL.md` that says whether
    /// the skill is served.
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        let descriptor = self.holder_of(uri)?;
        let root = self.root();
        let paths = paths_of(root.as_ref(), &descriptor).ok()?;
        let head = read_file(root.as_ref(), &descriptor, SKILL_FILE).ok()?;
        entry(&descriptor, &[(SKILL_FILE.to_string(), head)]).ok()?;
        let folder = folder_uri(&descriptor);
        let path = paths.into_iter().find(|path| format!("{folder}/{}", encoded(path)) == uri)?;
        read_file(root.as_ref(), &descriptor, &path).ok()
    }
}

/// AME-FR-VHJG: `skill://<source>/<skill name>`.
fn folder_uri(skill: &SkillDescriptor) -> String {
    format!("skill://{}/{}", skill.ecosystem.as_str(), utf8_percent_encode(&skill.name, SEGMENT))
}

fn encoded(path: &str) -> String {
    let segments: Vec<String> =
        path.split('/').map(|segment| utf8_percent_encode(segment, SEGMENT).to_string()).collect();
    segments.join("/")
}

/// AME-FR-AQXQ, AME-FR-VQOU: the entry of one skill, or why it is not served.
fn entry(descriptor: &SkillDescriptor, files: &[SkillFile]) -> Result<Skill, &'static str> {
    let folder = folder_uri(descriptor);
    let resources = files
        .iter()
        .map(|(path, bytes)| {
            SkillResource::from_bytes(format!("{folder}/{}", encoded(path)), bytes)
        })
        .collect();
    let text = files
        .iter()
        .find(|(path, _)| path == SKILL_FILE)
        .and_then(|(_, bytes)| std::str::from_utf8(bytes).ok())
        .ok_or("no_skill_file")?;
    let skill = Skill::new(
        format!("{folder}/{SKILL_FILE}"),
        frontmatter(text)?,
        SkillResources::Files(resources),
    );
    skill.validate().map_err(|_| "invalid_name")?;
    Ok(skill)
}

/// AME-FR-AQXQ: the whole frontmatter as JSON. A skill that gives no `name` or
/// no `description` is not valid for the extension.
fn frontmatter(text: &str) -> Result<SkillFrontmatter, &'static str> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let block = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
        .map(|(block, _)| block)
        .ok_or("no_frontmatter")?;
    yaml_serde::from_str(block).map_err(|_| "invalid_frontmatter")
}

/// The files of a skill, in path order.
fn files_of(
    root: Option<&RootFs>,
    descriptor: &SkillDescriptor,
) -> Result<Vec<SkillFile>, &'static str> {
    let paths = paths_of(root, descriptor)?;
    paths
        .into_iter()
        .map(|path| read_file(root, descriptor, &path).map(|bytes| (path, bytes)))
        .collect()
}

/// AME-FR-VQOU, AME-FR-QADE: the path of each file in the folder of a skill, in
/// order, within the limits of the extension. A symbolic link is no file.
fn paths_of(
    root: Option<&RootFs>,
    descriptor: &SkillDescriptor,
) -> Result<Vec<String>, &'static str> {
    if descriptor.ecosystem == Ecosystem::Builtin {
        let folder = format!("{}/", descriptor.folder_name);
        let paths = builtin::files().iter().filter_map(|(path, _)| path.strip_prefix(&folder));
        return Ok(paths.map(str::to_string).collect());
    }
    let root = root.ok_or("no_project")?;
    let folder = folder_of(descriptor);
    let mut paths = Vec::new();
    let mut bytes = 0;
    let mut folders = vec![String::new()];
    while let Some(within) = folders.pop() {
        let listed =
            root.list_dir(root.join(format!("{folder}{within}"))).map_err(|_| "unreadable")?;
        for found in listed {
            let path = format!("{within}{}", found.name);
            // The kind of the entry itself, so a link is not followed.
            let Ok(info) = root.file_info(root.join(format!("{folder}{path}"))) else { continue };
            match info.kind {
                EntryKind::Dir => folders.push(format!("{path}/")),
                EntryKind::File => {
                    bytes += info.size;
                    paths.push(path);
                }
                _ => {}
            }
            if paths.len() > MAX_FILES {
                return Err("too_many_files");
            }
            if bytes > MAX_BYTES {
                return Err("too_large");
            }
        }
    }
    paths.sort();
    Ok(paths)
}

/// The folder of a synthesis skill, relative to the project, with its `/`.
fn folder_of(descriptor: &SkillDescriptor) -> &str {
    descriptor.path.strip_suffix(SKILL_FILE).unwrap_or(&descriptor.path)
}

/// One file of a skill, by a path that [`paths_of`] gave.
fn read_file(
    root: Option<&RootFs>,
    descriptor: &SkillDescriptor,
    path: &str,
) -> Result<Vec<u8>, &'static str> {
    if descriptor.ecosystem == Ecosystem::Builtin {
        let text = builtin::builtin_skill_file(&descriptor.folder_name, path);
        return text.map(|text| text.as_bytes().to_vec()).ok_or("unreadable");
    }
    let root = root.ok_or("no_project")?;
    let absolute = root.join(format!("{}{path}", folder_of(descriptor)));
    root.access().read_regular_bytes(&absolute, MAX_BYTES).map_err(|_| "unreadable")
}

/// `resources/list`: the `SKILL.md` of each served skill.
pub(super) fn resource_of(skill: &Skill) -> Resource {
    Resource::new(skill.uri.clone(), skill.name().to_string())
        .with_description(skill.frontmatter.description.clone())
        .with_mime_type(mime_type(&skill.uri))
}

/// The MIME type of a file, from its extension.
pub(super) fn mime_type(uri: &str) -> &'static str {
    match uri.rsplit('.').next() {
        Some("md") => "text/markdown",
        Some("json") => "application/json",
        Some("yaml" | "yml") => "application/yaml",
        _ => "text/plain",
    }
}
