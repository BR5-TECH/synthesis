//! Tests for the built-in source, the per-agent filter, and the
//! `list_project_skills` command (`DSL-dynamic-skills-loading.md`).

use tauri::Manager;

use super::*;
use crate::logging::{LogBuffer, LogFilter, LogLevel};
use crate::tools::tests::{closed_project, demo_project, mounted, write_skill};

fn builtin_named<'a>(skills: &'a [SkillDescriptor], name: &str) -> Option<&'a SkillDescriptor> {
    skills.iter().find(|s| s.ecosystem == Ecosystem::Builtin && s.name == name)
}

// ---------------------------------------------------------------------------
// DSL-FR-WTPA / DSL-FR-UYMA / DSL-FR-YBDO — the embedded source
// ---------------------------------------------------------------------------

// DSL-FR-WTPA: every file under a skill folder is embedded, subfolders
// included, with a path relative to `resources/skills/`.
#[test]
fn the_build_embeds_every_file_of_a_skill_folder_with_its_subfolders() {
    let files = builtin::files();
    assert!(files.iter().any(|(path, _)| *path == "mermaid/SKILL.md"));
    assert!(
        files.iter().any(|(path, _)| *path == "mermaid/references/agentflow-beta.md"),
        "a file in a subfolder is embedded too",
    );
    let mut sorted: Vec<&str> = files.iter().map(|(p, _)| *p).collect();
    sorted.sort();
    assert_eq!(sorted, files.iter().map(|(p, _)| *p).collect::<Vec<_>>(), "sorted by path");
    for (path, _) in files {
        assert!(!path.contains('\\') && !path.starts_with('/'), "{path} is relative, with '/'");
    }
}

// PVC-FR-XKRM: a path and a name of an older conversation reach the skill in
// its current folder. Every other path stays as it is.
#[test]
fn a_legacy_skill_folder_is_read_as_the_current_one() {
    let (skills, _) = enumerate_builtin();
    for (legacy, current) in [
        ("surface-draft", "surface-task"),
        ("surface-change", "surface-openspec-change"),
        ("change-requests", "task-planning"),
    ] {
        let path = builtin::current_path(&builtin::virtual_path(legacy)).into_owned();
        assert_eq!(path, builtin::virtual_path(current));
        assert!(skills.iter().any(|s| s.path == path), "{path}");
        let args = serde_json::from_value(serde_json::json!({ "name": legacy })).unwrap();
        let skill = crate::tools::skill_load::resolve(&skills, &args).unwrap();
        assert_eq!(skill.path, path);
    }
    assert_eq!(
        builtin::current_path("builtin:change-requests/references/splitting.md"),
        "builtin:task-planning/references/splitting.md",
    );
    for path in [
        "builtin:task-planning/SKILL.md",
        "builtin:change-requests-2/SKILL.md",
        ".claude/skills/change-requests/SKILL.md",
        "change-requests",
    ] {
        assert_eq!(builtin::current_path(path), path);
    }
}

// DSL-FR-UYMA: every built-in skill the application ships is eligible.
#[test]
fn every_shipped_builtin_skill_is_eligible() {
    let (skills, excluded) = enumerate_builtin();
    assert!(excluded.is_empty(), "built-in skills that are not eligible: {excluded:?}");
    let folders: std::collections::BTreeSet<&str> = builtin::files()
        .iter()
        .filter_map(|(path, _)| path.strip_suffix("/SKILL.md"))
        .filter(|folder| !folder.contains('/'))
        .collect();
    assert_eq!(skills.len(), folders.len(), "one descriptor per skill folder");
}

// DSL-FR-YBDO / DSL-FR-12: the descriptor of a built-in skill.
#[test]
fn a_builtin_descriptor_has_the_builtin_ecosystem_and_a_virtual_path() {
    let (skills, _) = enumerate_builtin();
    let mermaid = builtin_named(&skills, "mermaid").expect("the mermaid skill");
    assert_eq!(mermaid.ecosystem, Ecosystem::Builtin);
    assert_eq!(mermaid.folder_name, "mermaid");
    assert_eq!(mermaid.path, "builtin:mermaid/SKILL.md");
    assert!(!mermaid.description.trim().is_empty());
    assert_eq!(Ecosystem::Builtin.as_str(), "builtin");
    assert_eq!(serde_json::to_value(Ecosystem::Builtin).unwrap(), "builtin");
}

// DSL-FR-HNSD, DSL-FR-UOFO: the `roadmap` skill says that a task is
// a proposal, every reference file that it names is embedded, and its
// description names no chart and no diagram.
#[test]
fn the_roadmap_skill_names_its_references_and_each_exists() {
    let skill = builtin_skill_file("roadmap", "SKILL.md").expect("SKILL.md");
    assert!(skill.contains("name: roadmap"));
    assert!(skill.contains("the deliverable of the discussion is an **edit to the plan**"));
    assert!(skill.contains("Record it with `propose_plan_changes`"));
    let named: Vec<&str> = skill
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|token| token.starts_with("references/") && token.ends_with(".md"))
        .collect();
    assert_eq!(named.len(), 8, "each reference is named in the procedure and the table");
    for file in &named {
        assert!(builtin_skill_file("roadmap", file).is_some(), "{file} is not embedded");
    }
    let description = skill.lines().find(|l| l.starts_with("description:")).unwrap().to_lowercase();
    for word in ["roadmap", "backlog", "delivery planning"] {
        assert!(description.contains(word), "{word}");
    }
    for word in ["chart", "diagram", "gantt", "timeline", "kanban"] {
        assert!(!description.contains(word), "{word}");
    }
}

// DSL-FR-HDPD / DSL-FR-KBME: the `a2ui` skill names its references, each is
// embedded, every surface example in its files is valid against the
// discussion catalog, and its description names panels and no diagram.
#[test]
fn the_a2ui_skill_names_its_references_and_its_examples_are_valid() {
    let skill = builtin_skill_file("a2ui", "SKILL.md").expect("SKILL.md");
    assert!(skill.contains("`Diagram`"), "a diagram can go in a panel");
    assert!(skill.contains("name: a2ui"));
    assert!(skill.contains("`show_surface`"));
    let mut named: Vec<&str> = skill
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|token| token.starts_with("references/") && token.ends_with(".md"))
        .collect();
    named.sort_unstable();
    named.dedup();
    assert_eq!(
        named,
        [
            "references/cards.md",
            "references/components.md",
            "references/documents.md",
            "references/examples.md"
        ]
    );
    let mut examples = 0;
    for file in std::iter::once("SKILL.md").chain(named.iter().copied()) {
        let text = builtin_skill_file("a2ui", file).unwrap_or_else(|| panic!("{file} is embedded"));
        for block in text.split("```json\n").skip(1) {
            let json = block.split("\n```").next().expect("a closed fence");
            let example: serde_json::Value =
                serde_json::from_str(json).unwrap_or_else(|e| panic!("{file}: {e}"));
            let components = example["components"].as_array().expect("components");
            let model = example.get("data_model").cloned().unwrap_or(serde_json::json!({}));
            crate::agent_surfaces::validate_surface(components, &model)
                .unwrap_or_else(|v| panic!("{file}: {v:?}"));
            examples += 1;
        }
    }
    assert!(examples >= 7, "one example for each card and the examples file: {examples}");
    let description = skill.lines().find(|l| l.starts_with("description:")).unwrap().to_lowercase();
    for word in ["panel", "form", "choice", "checklist", "comparison", "report", "a2ui"] {
        assert!(description.contains(word), "{word}");
    }
    for word in ["diagram", "chart"] {
        assert!(!description.contains(word), "{word}");
    }
    // AUI-FR-PMXJ: the cards reference names every card of the catalog.
    let cards = builtin_skill_file("a2ui", "references/cards.md").unwrap();
    for card in crate::agent_surfaces::validate::CARD_COMPONENTS {
        assert!(cards.contains(&format!("## {card}")), "{card}");
    }
}

// DSL-FR-HDPD: the `a2ui` skill names the media sources, and its components
// reference names every component and every function of the catalog.
#[test]
fn the_a2ui_skill_names_the_media_sources_and_the_whole_catalog() {
    let skill = builtin_skill_file("a2ui", "SKILL.md").expect("SKILL.md");
    let components = builtin_skill_file("a2ui", "references/components.md").expect("components");
    for text in [&skill, &components] {
        for source in ["`https://…`", "`project:<path>`", "`attachment:<digest>`"] {
            assert!(text.contains(source), "{source}");
        }
    }
    let catalog = crate::agent_surfaces::catalog();
    let names = |name: &str| {
        components.contains(&format!("`{name}`")) || components.contains(&format!("\"{name}\""))
    };
    let cards = crate::agent_surfaces::validate::CARD_COMPONENTS;
    let basic: Vec<&str> =
        catalog.component_names().into_iter().filter(|n| !cards.contains(n)).collect();
    assert!(basic.len() >= 20, "the basic components, the table, and the diagram: {basic:?}");
    for component in basic {
        assert!(names(component), "component {component}");
    }
    let functions = catalog.document()["functions"].as_object().expect("functions");
    assert_eq!(functions.len(), 14);
    for function in functions.keys() {
        assert!(names(function), "function {function}");
    }
}

// DSL-FR-VTMI: the `mermaid` skill names one reference file per diagram type,
// and every file it names is embedded and holds at least one diagram. Each
// diagram passes the check of a source that an agent writes (AUI-FR-XOVH).
#[test]
fn the_mermaid_skill_names_a_reference_for_each_diagram_type_and_each_exists() {
    let skill = builtin_skill_file("mermaid", "SKILL.md").expect("SKILL.md");
    assert!(skill.contains("**In a reply of a conversation**"));
    assert!(skill.contains("`Diagram`"), "a diagram can go in a panel");
    let named: Vec<&str> = skill
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|token| token.starts_with("references/") && token.ends_with(".md"))
        .collect();
    let embedded: Vec<&str> = builtin::files()
        .iter()
        .filter_map(|(path, _)| path.strip_prefix("mermaid/"))
        .filter(|path| path.starts_with("references/"))
        .collect();
    for file in &embedded {
        assert!(named.contains(file), "SKILL.md does not name {file}");
    }
    for file in &named {
        let text = builtin_skill_file("mermaid", file).unwrap_or_else(|| panic!("{file} missing"));
        assert!(text.contains("```mermaid"), "{file} holds no complete diagram");
        for block in text.split("```mermaid\n").skip(1) {
            let source = block.split("\n```").next().expect("a closed fence");
            assert_eq!(crate::diagram_source::check_source(source), Ok(()), "{file}: {source}");
        }
    }
    // The diagram types Mermaid 12.2.0 registers, by their declaration. A
    // type is covered when some reference file declares it.
    let all_text: String = embedded
        .iter()
        .map(|f| builtin_skill_file("mermaid", f).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    for keyword in [
        "flowchart",
        "sequenceDiagram",
        "classDiagram",
        "stateDiagram-v2",
        "erDiagram",
        "journey",
        "gantt",
        "pie",
        "quadrantChart",
        "requirementDiagram",
        "gitGraph",
        "C4Context",
        "C4Container",
        "C4Component",
        "C4Dynamic",
        "C4Deployment",
        "mindmap",
        "timeline",
        "sankey",
        "xychart",
        "block",
        "packet",
        "kanban",
        "architecture-beta",
        "radar-beta",
        "treemap",
        "agentflow-beta",
        "swimlane-beta",
        "treeView-beta",
        "eventmodeling",
        "ishikawa",
        "venn-beta",
        "usecase-beta",
        "wardley-beta",
        "cynefin-beta",
        "railroad-beta",
        "railroad-ebnf-beta",
        "railroad-abnf-beta",
        "railroad-peg-beta",
    ] {
        assert!(
            all_text.contains(&format!("```mermaid\n{keyword}"))
                || all_text.contains(&format!("---\n{keyword}"))
                || all_text.contains(&format!("\n{keyword}")),
            "no reference shows a {keyword} diagram",
        );
    }
}

/// The bodies of the ```` ```json ```` blocks of a Markdown text. A block of
/// another language, such as ```` ```jsonc ````, is not one of them.
fn json_blocks(text: &str) -> Vec<&str> {
    let mut blocks = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("```json\n") {
        let body = &rest[start + "```json\n".len()..];
        let end = body.find("\n```").expect("a ```json block is closed");
        blocks.push(&body[..end]);
        rest = &body[end + "\n```".len()..];
    }
    blocks
}

// DSL-FR-HWQZ, DSL-FR-NXRB: the `calm` skill is eligible, names one reference
// file per CALM concept, and every file it names is embedded. Each JSON
// example is a whole CALM document that declares the CALM 1.3 schema. The
// schema validation itself runs outside the build, against the bundled
// `@finos/calm-schema` files.
#[test]
fn the_calm_skill_names_a_reference_for_each_concept_and_each_example_is_a_document() {
    let (skills, _) = enumerate_builtin();
    let calm = builtin_named(&skills, "calm").expect("the calm skill is eligible");
    assert_eq!(calm.path, "builtin:calm/SKILL.md");
    for phrase in ["FINOS CALM 1.3", "architecture as code", "JSON"] {
        assert!(calm.description.contains(phrase), "the description lacks {phrase:?}");
    }

    let skill = builtin_skill_file("calm", "SKILL.md").expect("SKILL.md");
    assert!(skill.contains("**In a reply of a conversation**"));
    assert!(skill.contains("`Diagram`"), "a diagram can go in a panel");
    let named: Vec<&str> = skill
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|token| token.starts_with("references/") && token.ends_with(".md"))
        .collect();
    let embedded: Vec<&str> = builtin::files()
        .iter()
        .filter_map(|(path, _)| path.strip_prefix("calm/"))
        .filter(|path| path.starts_with("references/"))
        .collect();
    for concept in [
        "document",
        "nodes",
        "relationships",
        "interfaces",
        "flows",
        "controls",
        "complete-example",
    ] {
        let file = format!("references/{concept}.md");
        assert!(named.contains(&file.as_str()), "SKILL.md does not name {file}");
    }
    for file in &embedded {
        assert!(named.contains(file), "SKILL.md does not name {file}");
    }
    for file in &named {
        let text = builtin_skill_file("calm", file).unwrap_or_else(|| panic!("{file} missing"));
        assert!(text.contains("## Common mistakes"), "{file} has no common mistakes");
        let blocks = json_blocks(text);
        assert!(!blocks.is_empty(), "{file} holds no complete example");
        for (index, block) in blocks.iter().enumerate() {
            let document: serde_json::Value = serde_json::from_str(block)
                .unwrap_or_else(|e| panic!("{file} example {index} is not JSON: {e}"));
            let object = document
                .as_object()
                .unwrap_or_else(|| panic!("{file} example {index} is not an object"));
            assert_eq!(
                object.get("$schema").and_then(|v| v.as_str()),
                Some("https://calm.finos.org/release/1.3/meta/calm.json"),
                "{file} example {index} does not declare the CALM 1.3 schema",
            );
            assert_eq!(crate::diagram_source::check_calm(block, true), Ok(()), "{file} {index}");
        }
    }
}

// ---------------------------------------------------------------------------
// DSL-FR-LFCA — the embedded files
// ---------------------------------------------------------------------------

// DSL-FR-LFCA: a file relative to the skill folder, and none for the cases
// the requirement lists.
#[test]
fn builtin_skill_file_reads_inside_one_skill_folder_and_nowhere_else() {
    let reference = builtin_skill_file("mermaid", "references/agentflow-beta.md");
    assert!(reference.is_some_and(|t| t.contains("agentflow-beta")));
    assert_eq!(
        builtin_skill_file("mermaid", "./references//agentflow-beta.md"),
        reference,
        "`.` segments and repeated separators name the same file",
    );
    assert!(builtin_skill_file("mermaid", "references/no-such-diagram.md").is_none());
    assert!(builtin_skill_file("no-such-skill", "SKILL.md").is_none());
    assert!(builtin_skill_file("mermaid", "../mermaid/SKILL.md").is_none(), "no `..`");
    assert!(builtin_skill_file("mermaid", "references/../SKILL.md").is_none(), "no `..`");
    assert!(builtin_skill_file("mermaid", "/mermaid/SKILL.md").is_none(), "not absolute");
    assert!(builtin_skill_file("mermaid", "\\SKILL.md").is_none(), "not absolute");
    assert!(builtin_skill_file("mermaid", "C:/SKILL.md").is_none(), "not a drive path");
    assert!(builtin_skill_file("mermaid", "references\\..\\SKILL.md").is_none());
    assert!(builtin_skill_file("mermaid", "").is_none());
    assert!(builtin_skill_file("mermaid", "references").is_none(), "a folder is no file");
}

// ---------------------------------------------------------------------------
// DSL-FR-ZUFC / DSL-FR-QMRX / DSL-FR-RJKY — the built-in skills join every pass
// ---------------------------------------------------------------------------

// DSL-FR-ZUFC: an open project with no skill folder holds the built-in skills,
// in the registry and in the `skills` index, and DSL-FR-15 still orders by
// path with them after the project skills.
#[test]
fn every_pass_adds_the_builtin_skills_to_the_registry_and_the_index() {
    let empty = crate::tools::tests::empty_project();
    let indexer = empty.app.state::<Bm25Indexer>();
    let listed = list_skills(&indexer, &SkillFilter::empty());
    assert!(builtin_named(&listed, "mermaid").is_some(), "present with no skill folder");
    let ranked = search_skills(&indexer, "sequence diagram flowchart", 5, &SkillFilter::empty());
    assert!(ranked.iter().any(|r| r.skill.name == "mermaid"), "and rankable");

    let demo = demo_project();
    let indexer = demo.app.state::<Bm25Indexer>();
    let every = indexer.snapshot().skills().to_vec();
    let paths: Vec<&str> = every.iter().map(|s| s.path.as_str()).collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted, "DSL-FR-15: path order");
    assert_eq!(every.last().unwrap().ecosystem, Ecosystem::Builtin, "`builtin:` sorts last");
}

// DSL-FR-NXRB: a CALM query ranks `calm` first, and a query for a Mermaid
// chart type still ranks `mermaid` first.
#[test]
fn a_calm_query_ranks_calm_first_and_a_mermaid_query_ranks_mermaid_first() {
    let empty = crate::tools::tests::empty_project();
    let indexer = empty.app.state::<Bm25Indexer>();
    for (query, first) in [
        ("model a payment system as a FINOS CALM architecture", "calm"),
        ("draw a sequence diagram of the login flow", "mermaid"),
        ("sequence diagram flowchart", "mermaid"),
        // DSL-FR-UOFO: roadmap planning ranks `roadmap` first, and a Mermaid
        // chart type still ranks `mermaid` first.
        ("plan the roadmap for the next milestone", "roadmap"),
        ("break the payments epic into issues with acceptance criteria", "roadmap"),
        ("add new tickets to the backlog for audit logging", "roadmap"),
        ("draw a gantt chart of the release", "mermaid"),
        ("a timeline diagram of the project history", "mermaid"),
        ("a kanban board diagram", "mermaid"),
        // DSL-FR-KBME: a panel query ranks `a2ui` first.
        ("show the author a checklist panel", "a2ui"),
        ("let the author pick from a choice of options in a form", "a2ui"),
    ] {
        let ranked = search_skills(&indexer, query, 5, &SkillFilter::empty());
        let names: Vec<&str> = ranked.iter().map(|r| r.skill.name.as_str()).collect();
        assert_eq!(names.first(), Some(&first), "{query:?} ranks {names:?}");
    }
}

// DSL-FR-QMRX / DSL-FR-RJKY: a project skill named like a built-in skill is a
// second skill, not a replacement.
#[test]
fn a_project_skill_named_like_a_builtin_skill_does_not_replace_it() {
    let dir = tempfile::TempDir::new().unwrap();
    write_skill(
        dir.path(),
        ".claude/skills",
        "mermaid",
        "name: mermaid\ndescription: The project's own diagram notes.",
        "Project body.",
    );
    let fixture = mounted(dir);
    let indexer = fixture.app.state::<Bm25Indexer>();
    let filter = SkillFilter::with_project_paths([".claude/skills/mermaid/SKILL.md"]);
    let listed = list_skills(&indexer, &filter);
    let mermaids: Vec<(&str, Ecosystem)> = listed
        .iter()
        .filter(|s| s.name == "mermaid")
        .map(|s| (s.path.as_str(), s.ecosystem))
        .collect();
    assert_eq!(
        mermaids,
        vec![
            (".claude/skills/mermaid/SKILL.md", Ecosystem::Claude),
            ("builtin:mermaid/SKILL.md", Ecosystem::Builtin),
        ],
    );
}

// ---------------------------------------------------------------------------
// DSL-FR-VJZD / DSL-FR-15 / DSL-FR-16 — the filter
// ---------------------------------------------------------------------------

// DSL-FR-VJZD: the filter admits every built-in skill, and a project skill
// only by its path. A path naming nothing admits nothing. The fixture holds no
// synthesis skill, which `synthesis_tests.rs` covers.
#[test]
fn the_filter_admits_builtin_skills_and_selected_project_skills() {
    let fixture = demo_project();
    let indexer = fixture.app.state::<Bm25Indexer>();

    let none = list_skills(&indexer, &SkillFilter::empty());
    assert!(none.iter().all(|s| s.ecosystem == Ecosystem::Builtin));
    assert!(builtin_named(&none, "mermaid").is_some());

    let one = list_skills(
        &indexer,
        &SkillFilter::with_project_paths([
            ".claude/skills/analyst/SKILL.md",
            ".claude/skills/no-such-skill/SKILL.md",
        ]),
    );
    let project: Vec<&str> =
        one.iter().filter(|s| s.ecosystem != Ecosystem::Builtin).map(|s| s.path.as_str()).collect();
    assert_eq!(project, vec![".claude/skills/analyst/SKILL.md"]);
    assert!(builtin_named(&one, "mermaid").is_some(), "built-in skills are not selected");

    // A name is not an identity: selecting by name admits nothing.
    let by_name = list_skills(&indexer, &SkillFilter::with_project_paths(["analyst"]));
    assert!(by_name.iter().all(|s| s.ecosystem == Ecosystem::Builtin));
}

// DSL-FR-16: the filter applies before the limit, so a refused skill takes no
// place in the result.
#[test]
fn the_search_filter_applies_before_the_limit() {
    let fixture = demo_project();
    let indexer = fixture.app.state::<Bm25Indexer>();
    let query = "review a specification for internal contradictions";
    let open = search_skills(&indexer, query, 1, &SkillFilter::all_project());
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].skill.name, "analyst", "precondition: analyst ranks first");

    let deployer_only = SkillFilter::with_project_paths([".codex/skills/deployer/SKILL.md"]);
    let ranked = search_skills(&indexer, "deploy container image production", 1, &deployer_only);
    assert_eq!(ranked.len(), 1);
    assert_eq!(ranked[0].skill.name, "deployer");

    // A query that ranks the refused skill first and the admitted one below
    // it: a filter applied after the limit would answer an empty list here.
    let mixed = "review a specification for internal contradictions and deploy a container image";
    let open = search_skills(&indexer, mixed, 10, &SkillFilter::all_project());
    assert_eq!(open[0].skill.name, "analyst", "precondition: analyst ranks first");
    assert!(open.iter().any(|r| r.skill.name == "deployer"), "precondition: deployer matches");
    let refused = search_skills(&indexer, mixed, 1, &deployer_only);
    let names: Vec<&str> = refused.iter().map(|r| r.skill.name.as_str()).collect();
    assert_eq!(names, vec!["deployer"], "the refused skill takes no place, even ranked first");
    assert!(search_skills(&indexer, query, 0, &deployer_only).is_empty(), "a limit of zero");
}

// DSL-FR-15 / DSL-FR-16: with no project open, both answer an empty list,
// built-in skills included.
#[test]
fn a_closed_project_lists_and_ranks_no_skill_at_all() {
    let app = closed_project();
    let indexer = app.state::<Bm25Indexer>();
    assert!(list_skills(&indexer, &SkillFilter::empty()).is_empty());
    assert!(search_skills(&indexer, "diagram", 10, &SkillFilter::empty()).is_empty());
}

// ---------------------------------------------------------------------------
// DSL-FR-PEHR / DSL-FR-WJPI — `list_project_skills`
// ---------------------------------------------------------------------------

static DSL_BUFFER: LogBuffer = LogBuffer::new();

// DSL-FR-PEHR: every project skill in path order, never a built-in skill, and
// the typed refusal with no project open. DSL-FR-WJPI: one record each, naming
// the count or the reason and no path, name, or description.
#[test]
fn list_project_skills_returns_the_project_skills_and_logs_their_count() {
    DSL_BUFFER.clear();
    let fixture = demo_project();
    let indexer = fixture.app.state::<Bm25Indexer>();
    let skills = list_project_skills_logged(&fixture.handle(), &DSL_BUFFER, &indexer).unwrap();
    let paths: Vec<&str> = skills.iter().map(|s| s.path.as_str()).collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted);
    assert!(!skills.is_empty());
    assert!(skills.iter().all(|s| s.ecosystem != Ecosystem::Builtin));
    assert!(skills
        .iter()
        .any(|s| s.path == ".claude/skills/analyst/SKILL.md" && s.name == "analyst"));
    let json = serde_json::to_value(&skills[0]).unwrap();
    let mut keys: Vec<&str> = json.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    // DSL-FR-KWQE: the wire record also names the dropped copies.
    assert_eq!(keys, vec!["description", "ecosystem", "name", "path", "shadowedPaths"]);

    let closed = closed_project();
    let refused =
        list_project_skills_logged(closed.handle(), &DSL_BUFFER, &closed.state::<Bm25Indexer>());
    assert_eq!(refused, Err("no_project_open".to_string()));

    let page = DSL_BUFFER
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 100)
        .unwrap();
    assert_eq!(page.records.len(), 2);
    assert_eq!(page.records[0].level, LogLevel::Debug);
    assert_eq!(page.records[0].fields.get("skills").unwrap(), &serde_json::json!(skills.len()));
    assert_eq!(page.records[1].level, LogLevel::Warn);
    assert_eq!(page.records[1].fields.get("reason").unwrap(), "no_project_open");
    let text = serde_json::to_string(&page.records).unwrap();
    for leak in ["analyst", ".claude", "Review a specification"] {
        assert!(!text.contains(leak), "a record names {leak:?}");
    }
}

// DSL-FR-ZUFC: the built-in skills are present from the moment a content root
// is mounted, before its first pass, and again after a switch to another root
// — in the registry and in the `skills` index together (DSL-FR-18).
#[test]
fn the_builtin_skills_are_present_at_mount_before_any_pass() {
    let app = closed_project();
    let indexer = app.state::<Bm25Indexer>();
    let first = tempfile::TempDir::new().unwrap();
    let second = tempfile::TempDir::new().unwrap();
    for root in [first.path(), second.path()] {
        indexer.mount(&crate::fs::RootFs::for_root(root));
        let listed = list_skills(&indexer, &SkillFilter::empty());
        assert!(builtin_named(&listed, "mermaid").is_some(), "listed before any pass");
        let ranked = search_skills(&indexer, "draw a sequence diagram", 5, &SkillFilter::empty());
        assert!(ranked.iter().any(|r| r.skill.name == "mermaid"), "and rankable");
    }
}

// DSL-FR-YLQL, DSL-FR-LQTT: a search finds no surface skill, and a list gives
// them last, each with its surface. A skill on disk can not be one.
#[test]
fn a_surface_skill_is_listed_last_and_never_found() {
    let demo = demo_project();
    let indexer = demo.app.state::<Bm25Indexer>();
    let every = SkillFilter { every_project_skill: true, ..SkillFilter::default() };
    let listed = list_skills(&indexer, &every);
    let first = listed.iter().position(|s| s.surface.is_some()).expect("a surface skill");
    assert!(listed[first..].iter().all(|s| s.surface.is_some()));
    assert!(listed[..first].iter().any(|s| s.name == "formatter"), "{listed:?}");
    let ranked =
        search_skills(&indexer, "surface map plan delivery author", 50, &SkillFilter::empty());
    assert!(!ranked.is_empty());
    assert!(ranked.iter().all(|r| r.skill.surface.is_none()), "{ranked:?}");
}
