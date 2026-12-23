//! Two open projects, each with a connection of its own (AME-FR-GPRQ,
//! EXA-FR-KDUH, PWN-FR-ISOL).

use super::*;
use crate::project::ProjectState;
use crate::project_scope::ProjectScopes;

struct Two {
    app: tauri::App<tauri::test::MockRuntime>,
    _folders: Vec<TempDir>,
    port: u16,
    tokens: Vec<String>,
}

const IDS: [&str; 2] = ["/projects/one", "/projects/two"];

fn two() -> Two {
    let app = tauri::test::mock_app();
    app.manage(ProjectScopes::default());
    app.manage(crate::fs::FsAccessState::default());
    let settings = TempDir::new().unwrap();
    app.manage(GlobalSettingsStore::with_path(settings.path().join("synthesis.toml")));
    super::super::install(app.handle());
    let endpoint = agent_mcp_endpoint().unwrap();
    let mut folders = vec![settings];
    let mut tokens = Vec::new();
    for id in IDS {
        let folder = TempDir::new().unwrap();
        let root = crate::changes::canonicalize_lenient(folder.path());
        std::fs::write(root.join("same.md"), format!("The text of {id}\n")).unwrap();
        let name = id.rsplit('/').next().unwrap();
        let skill = root.join(".synthesis/skills").join(name);
        std::fs::create_dir_all(&skill).unwrap();
        let text = format!("---\nname: {name}\ndescription: Of {name}.\n---\n\nText.\n");
        std::fs::write(skill.join("SKILL.md"), text).unwrap();

        let scopes = app.state::<ProjectScopes>();
        let project = scopes.get::<ProjectState>(id);
        project.set_root(root.clone());
        project.set_anchor(id.to_string());
        let files = scopes.get::<crate::fs::FsAccessState>(id);
        files.install_for_worktree_and(&root, &root).unwrap();
        let governed = crate::fs::RootFs::for_root(&root);
        let indexer = scopes.get::<crate::bm25_index::Bm25Indexer>(id);
        indexer.mount(&governed);
        let pass = crate::bm25_index::PassScope::ALL;
        crate::project_scope::context::run_in(id, || {
            indexer.run_pass(app.handle(), &governed, pass, indexer.generation())
        })
        .expect("the pass publishes");
        let store = app.state::<GlobalSettingsStore>();
        let made = connections::create(&store, &endpoint, id, &[], "claude").unwrap();
        tokens.push(made.token);
        folders.push(folder);
    }
    Two { app, _folders: folders, port: endpoint.port(), tokens }
}

impl Two {
    fn rpc(&self, token: usize, method: &str, params: Value) -> Value {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let auth = format!("Bearer {}", self.tokens[token]);
        let (_, text) = agent_mcp::tests::post(self.port, Some(&auth), body.to_string().as_bytes());
        serde_json::from_str::<Value>(&text).unwrap()["result"].clone()
    }

    fn text(&self, token: usize, name: &str, arguments: Value) -> String {
        let params = json!({ "name": name, "arguments": arguments });
        self.rpc(token, "tools/call", params)["content"][0]["text"].as_str().unwrap().to_string()
    }
}

// AME-FR-GPRQ, AME-FR-VFTI, EXA-FR-KDUH: each token reaches the files, the
// skills, and the discussions of its own project. With that project closed, the
// open one never answers in its place.
#[test]
fn a_connection_reaches_its_own_project_alone() {
    let two = two();
    let read = |token| two.text(token, "read_file", json!({ "path": "same.md" }));
    assert_eq!(read(0), "The text of /projects/one\n");
    assert_eq!(read(1), "The text of /projects/two\n");
    let skills = |token| {
        let listed = two.rpc(token, "skills/list", json!({}))["skills"].to_string();
        ["one", "two"].map(|name| listed.contains(&format!("skill://synthesis/{name}/")))
    };
    assert_eq!((skills(0), skills(1)), ([true, false], [false, true]));

    let target = json!({ "kind": "artifact", "path": "same.md" });
    let opened = two.text(0, "open_discussion", json!({ "target": target, "comment": "Of one." }));
    let id = serde_json::from_str::<Value>(&opened).unwrap()["discussion_id"].clone();
    let discussion = json!({ "discussion_id": id });
    assert!(two.text(0, "read_discussion", discussion.clone()).contains("Of one."));
    assert!(two.text(1, "read_discussion", discussion).contains("No discussion has this id"));

    two.app.state::<ProjectScopes>().remove(IDS[0]);
    assert!(read(0).starts_with("Open the project one in Synthesis"), "{}", read(0));
    assert_eq!(skills(0), [false, false]);
    assert_eq!(read(1), "The text of /projects/two\n");
}
