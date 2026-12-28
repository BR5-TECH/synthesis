//! RFT-FR-KVTB, RFT-FR-GPAX, RFT-FR-WJXE, RFT-FR-ZHQN: which files the tool reads.

use super::*;
use crate::fs::RootFs;
use crate::project_settings::factory_settings::{save_factory_settings_to, FactorySettingsRecord};
use crate::scanning::{assign, ArtifactType, Scope};
use crate::tools::readable::NOT_AN_ARTIFACT;
use crate::tools::tests::mount_with_store;

const SECRET: &str = "NOTFORTHEAGENT";

/// A project whose types and HLD setting are in a store root that the agent
/// session does not reach.
struct Typed {
    project: Project,
    root: RootFs,
    _store: TempDir,
}

fn typed() -> Typed {
    let project = project();
    let (root, store) = mount_with_store(&project.fixture.app);
    for (rel, body) in [
        ("specifications/pay.md", "# Pay\n"),
        ("prompts/marked.md", "---\ntype: prompt\n---\n"),
        ("design/overview.md", "# HLD\n"),
        ("guides/setup.md", "# Setup\n"),
        ("README.md", SECRET),
        ("src/b.ts", SECRET),
    ] {
        write(&project.root, rel, body);
    }
    assign(&root, "guides", ArtifactType::Doc, Scope::Folder).unwrap();
    let factory = FactorySettingsRecord {
        hld_paths: Some(vec!["design/overview.md".into()]),
        ..FactorySettingsRecord::default()
    };
    save_factory_settings_to(&root, &factory).unwrap();
    Typed { project, root, _store: store }
}

fn call(tool: &FileReadTool<tauri::test::MockRuntime>, path: &str) -> Result<String, ToolRefusal> {
    block_on(tool.call(ReadFileArgs { path: path.to_string(), offset: None, limit: None }))
}

// RFT-FR-KVTB, RFT-FR-WJXE: a file with a type, inferred or assigned, and an HLD
// file are read. Every other file is refused before the read, and no part of it
// leaves the tool. A path that names no file keeps its own refusal.
#[test]
fn only_a_file_with_a_type_or_an_hld_file_is_read() {
    let typed = typed();
    let buffer: &'static LogBuffer = Box::leak(Box::new(LogBuffer::new()));
    let tool = typed.project.logged_tool(buffer);
    for (path, refusal) in [
        ("specifications/pay.md", None),
        ("prompts/marked.md", None),
        ("design/overview.md", None),
        ("guides/setup.md", None),
        ("src/b.ts", Some(NOT_AN_ARTIFACT)),
        ("specifications/../src/b.ts", Some(NOT_AN_ARTIFACT)),
        (".synthesis/library.toml", Some(NOT_AN_ARTIFACT)),
        // Not text, and refused before that is known.
        ("blob.png", Some(NOT_AN_ARTIFACT)),
        ("src/gone.ts", Some(crate::tools::FILE_NOT_FOUND)),
        ("src", Some(crate::tools::PATH_IS_FOLDER)),
    ] {
        let outcome = call(&tool, path);
        let text = outcome.as_ref().err().map(ToString::to_string);
        assert_eq!(text.as_deref(), refusal, "{path}");
        if refusal == Some(NOT_AN_ARTIFACT) {
            let refused = outcome.unwrap_err();
            assert_eq!(refused.kind(), ToolErrorKind::InvalidArgs);
            assert!(refused.retryable(), "the author can give the file a type");
        }
    }
    let records = rendered_records(buffer);
    assert!(records.contains("not_an_artifact"), "the record gives the reason");
    assert!(!records.contains(SECRET), "no record holds the text of a file");
}

// RFT-FR-ZHQN: a type that the author gives applies to the next call, with no
// scan between the two.
#[test]
fn a_new_type_applies_to_the_next_call() {
    let typed = typed();
    let tool = typed.project.tool();
    assert_eq!(call(&tool, "README.md").unwrap_err().to_string(), NOT_AN_ARTIFACT);
    assign(&typed.root, "README.md", ArtifactType::Doc, Scope::File).unwrap();
    assert_eq!(call(&tool, "README.md").unwrap(), SECRET);
}

// RFT-FR-GPAX: an input file of the turn is read, and no other file becomes
// readable with it.
#[test]
fn an_input_file_of_the_turn_is_read() {
    let typed = typed();
    let tool = typed.project.tool().with_input_files(vec!["src/b.ts".into()]);
    assert_eq!(call(&tool, "./src/b.ts").unwrap(), SECRET);
    assert_eq!(call(&tool, "src/a.ts").unwrap_err().to_string(), NOT_AN_ARTIFACT);
}
