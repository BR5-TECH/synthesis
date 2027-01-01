//! FTL-FR-PXOO, FDS-FR-ORXA, RCN-FR-TQFI, HLI-FR-ICDR: the text of HLD
//! parts. The HLD files are not source code, so a Factory agent reads them.

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::fs::RootFs;
use crate::logging::{log_warn, Domain, BUFFER};
use crate::project_settings::factory_settings::FactorySettingsRecord;

use super::hld::index::read_index;
use super::hld::item_links::Linker;
use super::hld::parse::{lines_text, PartKind};
use super::hld::HldIndex;

/// One HLD part with its text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldPartText {
    pub name: String,
    pub kind: PartKind,
    pub title: String,
    pub section: Option<String>,
    pub path: String,
    pub text: String,
    pub text_hash: String,
}

/// The part that `name` matches in the HLD files of `record`, or `None`.
pub fn part_of(root: &RootFs, record: &FactorySettingsRecord, name: &str) -> Option<HldPartText> {
    let (index, _) = read_index(root, record);
    let (file, part) = index.resolve(name)?;
    let source = root.read_text(&file.path).ok()?;
    Some(HldPartText {
        name: part.key.clone(),
        kind: part.kind,
        title: part.title.clone(),
        section: part.section.clone(),
        path: file.path.clone(),
        text: lines_text(&source, part.line, part.end_line),
        text_hash: part.text_hash.clone(),
    })
}

/// The title and the text of the part `name` of the open project.
pub fn part_text<R: Runtime>(app: &AppHandle<R>, name: &str) -> Option<(String, String)> {
    let root = super::settings::project_root(app).ok()?;
    let record = super::settings::read_record(&root).ok()?;
    part_of(&root, &record, name).map(|p| (p.title, p.text))
}

/// GSU-FR-MVCA: the most text of linked parts that one prompt takes.
const MAX_LINKED_TEXT: usize = 60_000;

/// HLI-FR-ICDR, GSU-FR-MVCA: the section of a prompt with the text of the
/// parts `names`, or `None` where they name no part, and the count of the parts
/// whose text does not fit. A part inside another linked part stands in the
/// text of that part.
pub fn linked_section(
    root: &RootFs,
    index: &HldIndex,
    names: &[String],
) -> (Option<String>, usize) {
    let mut linked: Vec<_> = index.parts().filter(|(_, p)| names.contains(&p.key)).collect();
    linked.sort_by_key(|(f, p)| (f.path.clone(), p.line, usize::MAX - p.end_line));
    let mut shown: Vec<(&str, usize)> = Vec::new();
    let mut out = String::new();
    let (mut used, mut left_out) = (0, 0);
    for (file, part) in linked {
        if shown.iter().any(|(path, end)| *path == file.path && part.end_line <= *end) {
            continue;
        }
        let Ok(source) = root.read_text(&file.path) else { continue };
        let text = lines_text(&source, part.line, part.end_line);
        out.push_str(&format!("\n### {} ({})\n\n", part.key, file.path));
        // A part that does not fit is not in `shown`, so a linked part inside
        // it can still give its text.
        if used + text.len() > MAX_LINKED_TEXT {
            left_out += 1;
            out.push_str(&format!(
                "The text of this part does not fit in this prompt. Read it in `{}`.\n",
                file.path
            ));
            continue;
        }
        used += text.len();
        out.push_str(&format!("{text}\n"));
        shown.push((&file.path, part.end_line));
    }
    ((!out.is_empty()).then(|| format!("## Linked HLD parts\n{out}")), left_out)
}

/// GSU-FR-MVCA: the section of the linked parts of the plan item whose task is
/// `task_id`, or `None` where no item links a part. A plan or an HLD that does
/// not read adds nothing.
pub fn task_section<R: Runtime>(app: &AppHandle<R>, task_id: &str) -> Option<String> {
    let root = super::settings::project_root(app).ok()?;
    let record = super::settings::read_record(&root).ok()?;
    // A project with no HLD file needs no plan read.
    if super::hld::index::hld_paths(&root, &record).is_empty() {
        return None;
    }
    let plan = super::hld::ops::read_plan(app)
        .inspect_err(|e| {
            log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "run prompt gets no linked hld parts",
                crate::log_fields! { "code" => &e.code },
            );
        })
        .ok()??;
    let (document, states) = &plan;
    let state = states.iter().find(|s| s.task.as_ref().is_some_and(|t| t.id == task_id))?;
    let (index, _) = read_index(&root, &record);
    let names = Linker::new(&index, document, states).of(&state.item_id).linked;
    let (section, left_out) = linked_section(&root, &index, &names);
    if left_out > 0 {
        log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "run prompt leaves out the text of linked hld parts",
            crate::log_fields! { "parts" => left_out },
        );
    }
    section
}

/// PCP-FR-BITD: whether `path` names an HLD file of the project in `root`.
pub fn is_hld_file(root: &RootFs, path: &str) -> bool {
    super::settings::read_record(root).is_ok_and(|record| {
        super::hld::index::hld_paths(root, &record).iter().any(|file| file == path)
    })
}

/// PPC-FR-XQMG: the HLD files of the open project.
pub fn hld_files<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    let Ok(root) = super::settings::project_root(app) else { return Vec::new() };
    let Ok(record) = super::settings::read_record(&root) else { return Vec::new() };
    super::hld::index::hld_paths(&root, &record)
}
