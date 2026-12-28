//! The documents of a surface (AUI-FR-KVWC to AUI-FR-WQPJ).

use serde_json::json;

use crate::agent_surfaces::documents::*;
use crate::agent_surfaces::*;
use crate::fs::RootFs;
use crate::logging::{LogBuffer, LogFilter, LogLevel};
use crate::scanning::{self, ArtifactType};

const REPORT: &str = "# Coverage\n\nMARKER text.\n";

/// A project, and the store of its conversations with one submitted surface that
/// holds a report `r1` beside a text.
struct Fixture {
    _dirs: [tempfile::TempDir; 2],
    root: RootFs,
    store: RootFs,
}

fn fixture() -> Fixture {
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let [root, store] = [&dirs[0], &dirs[1]]
        .map(|d| RootFs::for_root(crate::changes::canonicalize_lenient(d.path())));
    root.write_text_atomic("docs/taken.md", "Mine.").unwrap();
    let components = json!([
        {"id":"root","component":"Column","children":["t","r1"]},
        {"id":"t","component":"Text","text":"Hi"},
        {"id":"r1","component":"Document","title":"Coverage","source":REPORT}
    ]);
    let agent = json!({"kind":"agent","agentId":"g","handle":"Gerald"});
    let record = json!({
        "id": "surface-1", "discussionId": "d1", "target": {"kind":"project"}, "commentId": "c1",
        "catalogId": CATALOG_ID, "authoredBy": agent, "createdAt": "2026-01-01T00:00:00Z",
        "state": "submitted",
        "submission": {
            "name": "go", "sourceComponentId": "x", "context": {}, "dataModel": {},
            "by": {"kind":"human","login":"me"}, "at": "2026-01-01T00:00:00Z", "commentId": "c2",
        },
        "messages": [log::create_surface("surface-1", components.as_array().unwrap(), &json!({}))],
    });
    store.write_text_atomic(format!("{SURFACES_DIR}/surface-1.json"), &record.to_string()).unwrap();
    Fixture { _dirs: dirs, root, store }
}

fn named(surface: &str, component: &str) -> SurfaceDocumentRef {
    SurfaceDocumentRef { surface_id: surface.into(), component_id: component.into() }
}

// AUI-FR-DEVS, AUI-FR-WFEN: the report becomes a document of the project, with
// the text of the record.
#[test]
fn a_report_is_saved_as_a_document() {
    let f = fixture();
    for (location, name, path) in [
        (None, "coverage.md", "coverage.md"),
        (Some("docs/"), " Coverage 2.MD ", "docs/Coverage 2.MD"),
        (Some("new/folder"), "a.md", "new/folder/a.md"),
    ] {
        let saved = save_in(&f.store, &f.root, &named("surface-1", "r1"), location, name);
        let (node, bytes) = saved.expect(path);
        assert_eq!((node.path.as_str(), bytes), (path, REPORT.len()));
        assert_eq!(node.artifact_type, Some(ArtifactType::Doc), "{path}");
        assert_eq!(f.root.read_text(path).unwrap(), REPORT, "{path}");
    }
}

// AUI-FR-WFEN: the file has the line endings of the project, and a folder with a
// type gives it that type.
#[test]
fn a_saved_report_follows_the_project() {
    use crate::project_settings::{save_project_config_to, LineEndings, ProjectConfig};
    let f = fixture();
    let config = ProjectConfig { line_endings: LineEndings::Crlf, ..Default::default() };
    save_project_config_to(&f.root, config).unwrap();
    scanning::assign(&f.root, "docs", ArtifactType::Spec, scanning::Scope::Folder).unwrap();
    let saved = save_in(&f.store, &f.root, &named("surface-1", "r1"), Some("docs"), "a.md");
    assert_eq!(saved.unwrap().0.artifact_type, Some(ArtifactType::Spec));
    assert_eq!(f.root.read_text("docs/a.md").unwrap(), REPORT.replace('\n', "\r\n"));
}

// AUI-FR-KVWC, AUI-FR-LPPX: a refused save makes no file and changes none.
#[test]
fn a_refused_save_writes_nothing() {
    let f = fixture();
    let before = std::fs::read_dir(f.root.path().join("docs")).unwrap().count();
    for (surface, component, location, name, error) in [
        ("surface-1", "t", None, "a.md", ERR_DOCUMENT_NOT_FOUND),
        ("surface-1", "gone", None, "a.md", ERR_DOCUMENT_NOT_FOUND),
        ("surface-2", "r1", None, "a.md", ERR_SURFACE_NOT_FOUND),
        ("surface-1", "r1", None, " ", ERR_INVALID_NAME),
        ("surface-1", "r1", None, ".md", ERR_INVALID_NAME),
        ("surface-1", "r1", None, "a.txt", ERR_INVALID_NAME),
        ("surface-1", "r1", None, "docs/a.md", ERR_INVALID_NAME),
        ("surface-1", "r1", Some("../out"), "a.md", ERR_OUTSIDE_PROJECT),
        ("surface-1", "r1", Some(".git"), "a.md", ERR_OUTSIDE_PROJECT),
        ("surface-1", "r1", Some(".synthesis/x"), "a.md", ERR_OUTSIDE_PROJECT),
        ("surface-1", "r1", Some("docs"), "taken.md", ERR_ALREADY_EXISTS),
    ] {
        let saved = save_in(&f.store, &f.root, &named(surface, component), location, name);
        assert_eq!(saved.unwrap_err(), error, "{surface} {component} {location:?} {name:?}");
    }
    assert_eq!(f.root.read_text("docs/taken.md").unwrap(), "Mine.");
    assert_eq!(std::fs::read_dir(f.root.path().join("docs")).unwrap().count(), before);
    assert!(f.root.read_text("a.md").is_err());
}

// AUI-FR-WQPJ, AUI-FR-DNZK: each save leaves one record, with no text, no name,
// and no location.
#[test]
fn a_save_logs_its_outcome_and_no_content() {
    static BUFFER: LogBuffer = LogBuffer::new();
    let f = fixture();
    let app = tauri::test::mock_app();
    let report = named("surface-1", "r1");
    for name in ["SECRET.md", "SECRET.md"] {
        let _ = save_with(app.handle(), &BUFFER, &report, || {
            save_in(&f.store, &f.root, &report, Some("docs"), name)
        });
    }
    let filter = LogFilter { min_level: LogLevel::Debug, ..Default::default() };
    let records = BUFFER.query(&filter, None, 50).unwrap().records;
    let mut told: Vec<_> =
        records.iter().map(|r| (r.level, serde_json::to_value(&r.fields).unwrap())).collect();
    told.sort_by_key(|(level, _)| *level == LogLevel::Warn);
    let saved = json!({ "surfaceId": "surface-1", "bytes": REPORT.len() });
    let refused = json!({ "surfaceId": "surface-1", "error": ERR_ALREADY_EXISTS });
    assert_eq!(told, [(LogLevel::Info, saved), (LogLevel::Warn, refused)]);
    let all = serde_json::to_string(&records).unwrap();
    assert!(!all.contains("SECRET") && !all.contains("MARKER") && !all.contains("docs"), "{all}");
}
