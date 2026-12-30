//! CVL-FR-USRS, DSL-FR-KKYO: the `available_skills` section of a turn.

use super::*;
use crate::skills::{Ecosystem, SkillDescriptor, SkillFilter};

pub const TAG_AVAILABLE_SKILLS: &str = "available_skills";

/// DSL-FR-KKYO: the limits of the index, in characters. The last line has its
/// place in the first one.
const MAX_INDEX_CHARS: usize = 12_000;
const LAST_LINE_CHARS: usize = 80;
const MAX_DESCRIPTION_CHARS: usize = 300;

/// The kinds in the order of the index.
fn rank(ecosystem: Ecosystem) -> u8 {
    match ecosystem {
        Ecosystem::Builtin => 0,
        Ecosystem::Synthesis => 1,
        _ => 2,
    }
}

/// DSL-FR-KKYO: one line for each skill of `skills` that is no surface skill,
/// and a last line for the ones that did not fit.
pub(crate) fn skill_index(mut skills: Vec<SkillDescriptor>) -> String {
    skills.retain(|s| s.surface.is_none());
    skills.sort_by(|a, b| (rank(a.ecosystem), &a.path).cmp(&(rank(b.ecosystem), &b.path)));
    let total = skills.len();
    let mut out = String::new();
    let mut chars = 0;
    for (at, skill) in skills.iter().enumerate() {
        let description = skill.description.split_whitespace().collect::<Vec<_>>().join(" ");
        let cut: String = description.chars().take(MAX_DESCRIPTION_CHARS).collect();
        let more = if cut.len() < description.len() { "…" } else { "" };
        let line = format!("- {} ({}): {cut}{more}\n", skill.name, skill.path);
        chars += line.chars().count();
        if chars > MAX_INDEX_CHARS - LAST_LINE_CHARS {
            out.push_str(&format!("- {} more: find them with `search_skills`.\n", total - at));
            break;
        }
        out.push_str(&line);
    }
    out
}

/// CVL-FR-USRS: add the index of the skills of `filter` before
/// `discussion_history`, so it joins the part that a provider keeps.
pub(super) fn add_skill_index<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    filter: &SkillFilter,
    input: &mut Vec<InputSection>,
) {
    let Some(indexer) = app.try_project_store::<crate::bm25_index::Bm25Indexer>() else { return };
    let index = skill_index(crate::skills::list_skills(&indexer, filter));
    let at = input.iter().position(|s| s.tag == TAG_DISCUSSION_HISTORY);
    if let (Some(at), false) = (at, index.is_empty()) {
        input.insert(at, sections::section(TAG_AVAILABLE_SKILLS, Vec::new(), index));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(ecosystem: Ecosystem, name: &str, description: &str) -> SkillDescriptor {
        SkillDescriptor {
            path: format!("skills/{name}/SKILL.md"),
            ecosystem,
            folder_name: name.into(),
            name: name.into(),
            description: description.into(),
            shadowed_paths: Vec::new(),
            surface: None,
        }
    }

    // DSL-FR-KKYO: built-in, then synthesis, then project skills, each on one
    // line with at most 300 characters of its description, and no surface skill.
    #[test]
    fn the_index_has_one_line_for_each_skill_in_the_order_of_its_kind() {
        let surface = SkillDescriptor {
            surface: Some("map".into()),
            ..skill(Ecosystem::Builtin, "surface-map", "The Map.")
        };
        let index = skill_index(vec![
            skill(Ecosystem::Claude, "a-project", &"é".repeat(301)),
            skill(Ecosystem::Synthesis, "b-synthesis", "Two\n  lines."),
            surface,
            skill(Ecosystem::Builtin, "z-builtin", "Built in."),
        ]);
        let cut = "é".repeat(300);
        assert_eq!(
            index,
            format!(
                "- z-builtin (skills/z-builtin/SKILL.md): Built in.\n\
                 - b-synthesis (skills/b-synthesis/SKILL.md): Two lines.\n\
                 - a-project (skills/a-project/SKILL.md): {cut}…\n"
            )
        );
        assert_eq!(skill_index(Vec::new()), "");
    }

    // DSL-FR-WVRX: the cut description of `hld-design` still names the onboarding.
    #[test]
    fn the_index_line_of_hld_design_names_the_onboarding() {
        let empty = crate::tools::tests::empty_project();
        let indexer = tauri::Manager::state::<crate::bm25_index::Bm25Indexer>(&empty.app);
        let index = skill_index(crate::skills::list_skills(&indexer, &SkillFilter::empty()));
        let line = index.lines().find(|l| l.starts_with("- hld-design ")).expect("a line");
        for words in ["empty HLD outline", "existing design document"] {
            assert!(line.contains(words), "{words}: {line}");
        }
    }

    // DSL-FR-KKYO: the size limit, and the line that says what was left out.
    #[test]
    fn a_long_index_names_how_to_find_the_rest() {
        let many =
            (0..100).map(|i| skill(Ecosystem::Claude, &format!("s{i:03}"), &"x".repeat(300)));
        let index = skill_index(many.collect());
        let lines: Vec<&str> = index.lines().collect();
        let listed = lines.len() - 1;
        assert_eq!(
            lines[listed],
            format!("- {} more: find them with `search_skills`.", 100 - listed)
        );
        assert!(index.chars().count() <= MAX_INDEX_CHARS, "{}", index.chars().count());
        assert!(listed > 30, "{listed}");
    }
}
