//! The permission levels of a remote agent: the tools of each level, the check
//! at each call, and what the agent is told (RAC-FR-BDWC to RAC-FR-GHVK).

use std::collections::HashSet;
use std::path::Path;

use serde_json::Value;

use crate::openspec::detection::{SPECS_DIR, SPEC_FILE};
use crate::remote_agents::conversation::{Callee, Level};
use crate::tools;
use crate::tools::factory_tools;

/// RAC-FR-ERQI.
const TALK: [&str; 3] = [
    tools::ask_user_comment::NAME,
    tools::ask_discussion_questions::NAME,
    tools::show_surface::NAME,
];

/// RAC-FR-TBHM.
const READ: [&str; 16] = [
    tools::spec_search::NAME,
    factory_tools::LIST_SPECIFICATIONS,
    tools::openspec_list_specs::NAME,
    tools::openspec_read_spec::NAME,
    tools::openspec_list_changes::NAME,
    tools::file_read::NAME,
    tools::task_search::NAME,
    tools::task_read::NAME,
    tools::note_search::NAME,
    factory_tools::LIST_HLD_PARTS,
    factory_tools::READ_HLD_PART,
    tools::plan_issue_read::LIST_NAME,
    tools::plan_issue_read::SEARCH_NAME,
    tools::plan_issue_read::READ_NAME,
    tools::plan_issue_read::milestones::NAME,
    tools::ticket_search::NAME,
];

/// RAC-FR-MTMC.
const PROPOSE: [&str; 10] = [
    tools::propose_task_changes::NAME,
    tools::propose_new_task::NAME,
    tools::propose_new_change::NAME,
    tools::propose_change_edits::NAME,
    tools::propose_prompt_changes::NAME,
    tools::propose_diagram_changes::NAME,
    tools::propose_plan_changes::NAME,
    factory_tools::PROPOSE_QUEUE_CHANGE,
    factory_tools::PROPOSE_RUN_START,
    factory_tools::PROPOSE_FOCUS,
];

/// The lowest level that gives the tool `name`, or `None` where no level does
/// (RAC-FR-LENR).
fn level_of(name: &str) -> Option<Level> {
    [(Level::Talk, &TALK[..]), (Level::Read, &READ[..]), (Level::Propose, &PROPOSE[..])]
        .into_iter()
        .find(|(_, names)| names.contains(&name))
        .map(|(level, _)| level)
}

/// RAC-FR-JHXA: the tool name that a log record can hold. A remote agent
/// chooses the names that it sends, so only a name of a level is written.
pub(in crate::agent_conversations) fn logged_name(name: &str) -> &str {
    match level_of(name) {
        Some(_) => name,
        None => "other",
    }
}

pub(in crate::agent_conversations) fn allows(level: Level, name: &str) -> bool {
    level_of(name).is_some_and(|needed| needed <= level)
}

/// RAC-FR-GHVK: why the call of `name` does not run, in words for the agent.
/// `level` is the effective level now, `None` where the agent is turned off.
pub(super) fn refusal(level: Option<Level>, name: &str) -> Option<String> {
    let Some(level) = level else {
        return Some(
            "Refused: the author turned this remote agent off. No further tool runs. Answer with \
             what you have."
                .to_string(),
        );
    };
    let why = match level_of(name) {
        Some(needed) if needed <= level => return None,
        Some(needed) => format!(
            "Refused: `{name}` needs the permission level `{}`, and your level is `{}`.",
            needed.code(),
            level.code(),
        ),
        None => format!("Refused: no permission level gives `{name}` to a remote agent."),
    };
    Some(why)
}

/// How one row of a list names its file or folder.
type PathOf = fn(&Value) -> Option<String>;

/// The file of the capability `id` of `read_openspec_spec`.
pub(super) fn capability_file(id: &str) -> String {
    format!("{SPECS_DIR}/{id}/{SPEC_FILE}")
}

/// RAC-FR-QMVD: the result of a list tool without each entry whose file or
/// folder git ignores. A result of another tool stays as it is.
pub(in crate::agent_conversations) fn without_ignored(
    root: &Path,
    name: &str,
    result: String,
) -> String {
    let lists: &[(&str, PathOf)] = match name {
        tools::openspec_list_specs::NAME => {
            &[("capabilities", |row| row["id"].as_str().map(capability_file))]
        }
        tools::openspec_list_changes::NAME => {
            &[("changes", |row| row["path"].as_str().map(str::to_string))]
        }
        factory_tools::LIST_HLD_PARTS => &[
            ("parts", |row| row["path"].as_str().map(str::to_string)),
            ("hldFiles", |row| row["path"].as_str().map(str::to_string)),
        ],
        _ => return result,
    };
    // A list that cannot be read cannot be checked, so none of it goes.
    let unread = || "Refused: the list could not be checked against the ignore rules.".to_string();
    let Ok(mut value) = serde_json::from_str::<Value>(&result) else { return unread() };
    for (key, path_of) in lists {
        let Some(rows) = value.get_mut(*key).and_then(Value::as_array_mut) else { return unread() };
        rows.retain(|row| path_of(row).is_some_and(|path| file_refusal(root, &path).is_none()));
    }
    if name == factory_tools::LIST_HLD_PARTS && keep_listed_parts(&mut value).is_none() {
        return unread();
    }
    value.to_string()
}

/// RAC-FR-QMVD: a finding and a changed section of `list_hld_parts` name a part
/// and no file. Keep one only where its part is still in `parts`. `None` where a
/// list cannot be read.
fn keep_listed_parts(value: &mut Value) -> Option<()> {
    let names: HashSet<String> = value["parts"]
        .as_array()?
        .iter()
        .filter_map(|row| row["name"].as_str().map(str::to_string))
        .collect();
    let listed = |name: &Value| name.as_str().is_some_and(|n| names.contains(n));
    value.get_mut("findings")?.as_array_mut()?.retain(|finding| listed(&finding["part"]));
    value.get_mut("changedSections")?.as_array_mut()?.retain(listed);
    Some(())
}

/// RAC-FR-AVBL: whether a remote agent can read the file `path` of the project
/// root. Git-ignored files, the repository, and each path outside the project
/// are refused.
pub(super) fn file_refusal(root: &Path, path: &str) -> Option<String> {
    let refused = || {
        Some(
            "Refused: a remote agent reads only a file of the project that git does not ignore. \
             Give a path from the project root."
                .to_string(),
        )
    };
    let Some(relative) = crate::remote_delegation::files::plain_relative(path.trim()) else {
        return refused();
    };
    match crate::remote_delegation::files::is_ignored(root, &relative) {
        true => refused(),
        false => None,
    }
}

/// RAC-FR-OHNI: the instructions of a remote agent. `rules` are the rules of
/// the document language and of the language of the spoken part.
pub(in crate::agent_conversations) fn instructions(callee: &Callee, rules: &str) -> String {
    let title = match callee.title.is_empty() {
        true => String::new(),
        false => format!(" ({})", callee.title),
    };
    let abilities = match callee.effective {
        Level::Talk => {
            "You answer, ask the author questions, and show panels. You cannot read the project \
             beyond the material below."
        }
        Level::Read => {
            "You answer, ask the author questions, and show panels. You also search and read the \
             project with the read tools you were given. Use them before you state a fact of the \
             project."
        }
        Level::Propose => {
            "You answer, ask the author questions, and show panels. You also search and read the \
             project, and offer changes with the `propose_` tools. A proposal changes nothing \
             until the author accepts it."
        }
    };
    format!(
        "You are `@{nickname}`{title}, a remote agent in a conversation of a software project. The \
         author called you by name.\n\nThe text of your answer becomes your comment in the \
         discussion. Write it in Markdown, and answer the current comment with the material \
         below.\n\nYour permission level is `{level}`. {abilities} A question, a panel, or a \
         proposal ends your turn, and what the author answers starts your next one. You can use \
         only the tools you were given. You need no other knowledge of the application that sends \
         this.\n\nPut one `<spoken>…</spoken>` tag in your answer, and in each question and panel \
         message: one or two short sentences that a voice can read aloud.\n\n{rules}",
        nickname = callee.nickname,
        level = callee.effective.code(),
    )
}

/// A tool description of this application can tell a model to load a skill,
/// which a remote agent cannot do. Those sentences go.
pub(in crate::agent_conversations) fn describe_for_remote(
    definitions: &mut [rig::completion::ToolDefinition],
) {
    for definition in definitions {
        definition.description = definition
            .description
            .split_inclusive(". ")
            .filter(|s| !s.contains("load_skill") && !s.contains("skill before you write"))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RAC-FR-ERQI, RAC-FR-TBHM, RAC-FR-MTMC, RAC-FR-LENR, RAC-FR-GHVK: each
    // level gives its tools and those below it, and no level gives another tool.
    #[test]
    fn a_call_above_the_level_is_refused_with_its_reason() {
        let refused = |level, name| refusal(level, name).is_some();
        for (name, lowest) in [
            ("ask_user_comment", Some(Level::Talk)),
            ("show_surface", Some(Level::Talk)),
            ("read_file", Some(Level::Read)),
            ("read_task", Some(Level::Read)),
            ("propose_task_edits", Some(Level::Propose)),
            ("propose_focus", Some(Level::Propose)),
            ("decide_task_edits", None),
            ("create_document", None),
            ("search_documents", None),
            ("delegate", None),
            ("remember", None),
            ("load_skill", None),
        ] {
            for level in [Level::Talk, Level::Read, Level::Propose] {
                let given = lowest.is_some_and(|needed| needed <= level);
                assert_eq!(allows(level, name), given, "{name} at {level:?}");
                assert_eq!(refused(Some(level), name), !given, "{name} at {level:?}");
            }
            assert!(refused(None, name), "{name}: an agent that is turned off");
        }
        let why = refusal(Some(Level::Talk), "read_file").unwrap();
        assert!(why.contains("`read`") && why.contains("`talk`"), "{why}");
    }

    // RAC-FR-QMVD: a list names no entry whose file or folder git ignores, and
    // no finding or changed section of a part of such a file.
    #[test]
    fn a_list_leaves_out_the_ignored_entries() {
        let dir = tempfile::tempdir().unwrap();
        git2::Repository::init(dir.path()).unwrap();
        let ignored = "openspec/specs/hidden/\nopenspec/changes/hidden/\ndocs/secret.md\n";
        std::fs::write(dir.path().join(".gitignore"), ignored).unwrap();
        std::fs::create_dir_all(dir.path().join("openspec/changes/hidden")).unwrap();
        for (name, rows, kept) in [
            (
                "list_openspec_specs",
                r#"{"capabilities":[{"id":"hidden"},{"id":"auth"}]}"#,
                r#"{"capabilities":[{"id":"auth"}]}"#,
            ),
            (
                "list_openspec_changes",
                r#"{"changes":[{"path":"openspec/changes/hidden/"},{"path":"openspec/changes/a/"}]}"#,
                r#"{"changes":[{"path":"openspec/changes/a/"}]}"#,
            ),
            (
                "list_hld_parts",
                r#"{"parts":[{"name":"Keys","path":"docs/secret.md"},{"name":"Login","path":"docs/HLD.md"}],"findings":[{"part":"Keys","text":"a"},{"part":"Login","text":"b"}],"changedSections":["Keys","Login","Removed"],"hldFiles":[{"path":"docs/HLD.md"}]}"#,
                r#"{"parts":[{"name":"Login","path":"docs/HLD.md"}],"findings":[{"part":"Login","text":"b"}],"changedSections":["Login"],"hldFiles":[{"path":"docs/HLD.md"}]}"#,
            ),
            (
                "list_hld_parts",
                r#"{"parts":[],"hldFiles":[]}"#,
                "Refused: the list could not be checked against the ignore rules.",
            ),
            (
                "list_openspec_specs",
                r#"{"specs":[{"id":"hidden"}]}"#,
                "Refused: the list could not be checked against the ignore rules.",
            ),
        ] {
            assert_eq!(without_ignored(dir.path(), name, rows.to_string()), kept, "{name}");
        }
    }
}
