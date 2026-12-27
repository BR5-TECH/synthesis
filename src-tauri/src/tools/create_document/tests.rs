use tauri::Manager;

use super::*;
use crate::delivery::github::tests::fake::Harness;
use crate::factory::hld_text::hld_files;
use crate::factory::orchestrator::tests_fake::flow_harness;
use crate::tools::tests::block_on;

/// A project with one file that stands already.
fn project() -> Harness {
    let h = flow_harness();
    h.write("README.md", "# Shop\n");
    h.write("src/main.rs", "fn main() {}\n");
    // TLC-FR-13: the tools answer from the mounted project.
    h.app.manage(crate::bm25_index::Bm25Indexer::default());
    h.app.state::<crate::bm25_index::Bm25Indexer>().mount(&h.root());
    h
}

fn create(h: &Harness, args: serde_json::Value) -> Result<CreateDocumentOutput, ToolRefusal> {
    use rig::tool::PortableTool;
    let tool = CreateDocumentTool::new(h.handle(), OwnedRoots::new(h.root(), h.machine_store()));
    block_on(tool.call(serde_json::from_value(args).unwrap()))
}

// CDT-FR-GVTB, CDT-FR-LSHO, HLI-FR-MNWL: the file is made with its text, or
// empty, in a folder that can be new. A document can be edited after that, and
// each HLD file stands in the HLD files of the project, one for each component.
#[test]
fn a_document_is_made_and_the_project_knows_what_it_is() {
    let h = project();
    let root = h.root();
    for (path, content, hld, files) in [
        ("docs/guides/refunds.md", Some("# Refunds\n"), false, &[][..]),
        ("docs/HLD.md", None, true, &["docs/HLD.md"][..]),
        (
            "server/docs/design.md",
            Some("# Server\n"),
            true,
            &["docs/HLD.md", "server/docs/design.md"][..],
        ),
    ] {
        let args = serde_json::json!({ "path": path, "content": content, "hld": hld });
        let made = create(&h, args).expect(path);
        assert_eq!(made, CreateDocumentOutput { created: true, path: path.into() });
        assert_eq!(root.read_text(path).unwrap(), content.unwrap_or_default(), "{path}");
        assert_eq!(hld_files(&h.handle()), files, "{path}");
        let edits = crate::prompt_proposals::require_prompt_artifact(&root, path);
        assert!(edits.is_ok(), "{path} takes edits");
    }
}

// CDT-FR-WNAY: a path that is taken, or that is not in the project, makes
// nothing and changes nothing.
#[test]
fn a_refused_call_changes_nothing() {
    let h = project();
    for (path, refusal) in [
        ("README.md", EXISTS),
        ("", BAD_PATH),
        ("../out.md", BAD_PATH),
        ("/etc/out.md", BAD_PATH),
        (".git/HLD.md", BAD_PATH),
        (".GIT/hooks/post-commit", BAD_PATH),
        (".git./hooks/post-commit", BAD_PATH),
        (".git\\hooks\\post-commit", BAD_PATH),
        ("vendor/lib/.Git/hooks/post-commit", BAD_PATH),
        (".Synthesis/HLD.md", BAD_PATH),
        ("docs/", BAD_PATH),
        ("src", EXISTS),
    ] {
        let args = serde_json::json!({ "path": path, "content": "x", "hld": true });
        assert_eq!(create(&h, args).unwrap_err(), refusal, "{path:?}");
    }
    assert_eq!(h.root().read_text("README.md").unwrap(), "# Shop\n");
    assert!(hld_files(&h.handle()).is_empty());
}

// CDT-FR-WWNK: a document with a diagram that does not draw makes no file, and the
// agent gets the error. A text that is no diagram of the file is not checked.
#[test]
fn a_document_with_a_broken_diagram_is_not_made() {
    let h = project();
    let calm = r#"{"nodes": [{"unique-id": "a", "node-type": "service", "name": "A", "description": "A."}]}"#;
    let broken = "# Flow\n\n```mermaid\nflowchart TD\n  A --> B\n```\n\n```mermaid\nflowchart TD\n  A[ --> B\n```\n";
    for (path, content, error) in [
        (
            "docs/new/Flow.MD",
            broken,
            Some("- Diagram 2 of 2 (`mermaid`, first line `flowchart TD`): Diagram parse error ("),
        ),
        (
            "docs/new/Shop.CALM.JSON",
            r#"{"nodes": [{}]}"#,
            Some("does not match the CALM 1.3 schema"),
        ),
        ("docs/new/flow.markdown", broken, Some("Diagram parse error (")),
        ("docs/new/good.calm.json", calm, None),
        ("docs/new/empty.calm.json", "", None),
        ("docs/new/notes.txt", broken, None),
    ] {
        let made = create(&h, serde_json::json!({ "path": path, "content": content }));
        assert_eq!(h.root().read_text(path).is_ok(), error.is_none(), "{path}");
        let Some(error) = error else {
            assert!(made.is_ok(), "{path}: {made:?}");
            continue;
        };
        let refusal = made.expect_err(path);
        assert!(refusal.retryable(), "{path}");
        assert_eq!(refusal.reason(), "broken_diagram", "{path}");
        let message = refusal.to_string();
        assert!(message.starts_with("A diagram in the document does not draw.\n"), "{message}");
        assert!(message.contains(error), "{path}: {message}");
    }
}
