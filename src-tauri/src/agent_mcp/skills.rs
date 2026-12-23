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
        if let Ok(indexer) = crate::tools::require_open_project(&self.app) {
            let synthesis = crate::skills::list_skills(&indexer, &external_filter())
                .into_iter()
                .filter(|skill| skill.ecosystem == Ecosystem::Synthesis);
            skills.extend(synthesis);
        }
        skills
    }

    /// The skill of a URI, with its files.
    fn find(&self, uri: &str) -> Option<(Skill, Vec<SkillFile>)> {
        let descriptor = self
            .descriptors()
            .into_iter()
            .find(|skill| uri.starts_with(&format!("{}/", folder_uri(skill))))?;
        let files = files_of(self.root().as_ref(), &descriptor).ok()?;
        let skill = entry(&descriptor, &files).ok()?;
        Some((skill, files))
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
        self.find(uri).map(|(skill, _)| skill).filter(|skill| skill.uri == uri)
    }

    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        let (skill, files) = self.find(uri)?;
        let folder = skill.uri.strip_suffix(SKILL_FILE)?.to_string();
        files
            .into_iter()
            .find(|(path, _)| format!("{folder}{}", encoded(path)) == uri)
            .map(|(_, bytes)| bytes)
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
    if descriptor.ecosystem == Ecosystem::Builtin {
        let folder = format!("{}/", descriptor.folder_name);
        return Ok(builtin::files()
            .iter()
            .filter_map(|(path, text)| Some((path.strip_prefix(&folder)?, text)))
            .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
            .collect());
    }
    let root = root.ok_or("no_project")?;
    let folder = descriptor.path.strip_suffix(SKILL_FILE).unwrap_or(&descriptor.path);
    let mut files = Vec::new();
    let mut left = MAX_BYTES;
    let mut folders = vec![String::new()];
    while let Some(within) = folders.pop() {
        let listed =
            root.list_dir(root.join(format!("{folder}{within}"))).map_err(|_| "unreadable")?;
        for found in listed {
            let path = format!("{within}{}", found.name);
            let absolute = root.join(format!("{folder}{path}"));
            // AME-FR-QADE: the kind of the entry itself, so a link is no file.
            match root.file_info(&absolute).map(|info| info.kind) {
                Ok(EntryKind::Dir) => folders.push(format!("{path}/")),
                Ok(EntryKind::File) => {
                    if files.len() == MAX_FILES {
                        return Err("too_many_files");
                    }
                    let bytes =
                        root.access().read_regular_bytes(&absolute, left).map_err(|e| match e {
                            crate::fs::FsError::TooLarge { .. } => "too_large",
                            _ => "unreadable",
                        })?;
                    left -= bytes.len() as u64;
                    files.push((path, bytes));
                }
                _ => {}
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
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
