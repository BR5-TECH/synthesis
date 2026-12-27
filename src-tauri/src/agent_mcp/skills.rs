//! The one skill of a connection grant, over the MCP skills extension
//! (AME-FR-OLKK, AME-FR-VFTI, AME-FR-VHJG, AME-FR-AQXQ, AME-FR-QADE,
//! EXA-FR-UGCT). It is a built-in skill, so nothing here reads the disk.

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use rmcp::model::{Resource, Skill, SkillFrontmatter, SkillResource, SkillResources};

use crate::skills::{builtin, SKILL_FILE};

/// EXA-FR-UGCT: the name of the skill, and of its folder.
pub const INTAKE_SKILL: &str = "synthesis-intake";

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

/// EXA-FR-UGCT.
pub struct IntakeSkill;

impl SkillSource for IntakeSkill {
    fn list(&self) -> Vec<Skill> {
        entry(INTAKE_SKILL, &files_of(INTAKE_SKILL)).into_iter().collect()
    }

    fn get(&self, uri: &str) -> Option<Skill> {
        self.list().into_iter().find(|skill| skill.uri == uri)
    }

    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        let files = files_of(INTAKE_SKILL).into_iter();
        let folder = folder_uri(INTAKE_SKILL);
        let mut found = files.filter(|(path, _)| format!("{folder}/{}", encoded(path)) == uri);
        found.next().map(|(_, bytes)| bytes)
    }
}

/// AME-FR-VHJG: `skill://builtin/<skill name>`.
fn folder_uri(name: &str) -> String {
    format!("skill://builtin/{}", utf8_percent_encode(name, SEGMENT))
}

fn encoded(path: &str) -> String {
    let segments: Vec<String> =
        path.split('/').map(|segment| utf8_percent_encode(segment, SEGMENT).to_string()).collect();
    segments.join("/")
}

/// The files of a built-in skill, in path order.
fn files_of(folder: &str) -> Vec<SkillFile> {
    let within = format!("{folder}/");
    let files = builtin::files().iter();
    let mut files: Vec<SkillFile> = files
        .filter_map(|(path, text)| {
            Some((path.strip_prefix(&within)?.to_string(), text.as_bytes().to_vec()))
        })
        .collect();
    files.sort();
    files
}

/// AME-FR-AQXQ: the entry of a skill. A built-in skill is always valid, which a
/// test proves.
fn entry(name: &str, files: &[SkillFile]) -> Option<Skill> {
    let folder = folder_uri(name);
    let resources = files
        .iter()
        .map(|(path, bytes)| {
            SkillResource::from_bytes(format!("{folder}/{}", encoded(path)), bytes)
        })
        .collect();
    let (_, bytes) = files.iter().find(|(path, _)| path == SKILL_FILE)?;
    let skill = Skill::new(
        format!("{folder}/{SKILL_FILE}"),
        frontmatter(std::str::from_utf8(bytes).ok()?)?,
        SkillResources::Files(resources),
    );
    skill.validate().ok()?;
    Some(skill)
}

/// AME-FR-AQXQ: the whole frontmatter as JSON.
fn frontmatter(text: &str) -> Option<SkillFrontmatter> {
    let block = text.strip_prefix("---\n")?.split_once("\n---")?.0;
    yaml_serde::from_str(block).ok()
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
