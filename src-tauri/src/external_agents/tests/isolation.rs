//! Two open projects, each with a connection of its own (AME-FR-GPRQ,
//! EXA-FR-KDUH, PWN-FR-ISOL).

use super::*;
use crate::project::ProjectState;
use crate::project_scope::ProjectScopes;

fn request(title: &str) -> crate::factory::intake::model::StoredRequest {
    serde_json::from_value(json!({
        "id": "r1", "title": title, "text": "Text.", "createdAt": "2026-01-01T00:00:00Z",
        "discussionId": "d1",
        "source": { "kind": "external_agent", "connectionId": "c1", "name": "claude" },
    }))
    .expect("a request")
}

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

        let scopes = app.state::<ProjectScopes>();
        let project = scopes.get::<ProjectState>(id);
        project.set_root(root.clone());
        project.set_anchor(id.to_string());
        let files = scopes.get::<crate::fs::FsAccessState>(id);
        files.install_for_worktree_and(&root, &root).unwrap();
        let store = crate::graduation::GraduationState::rooted_at(root.join("runs"));
        scopes.set(id, store);
        project.set_store(root.clone());
        // One request in each project, with the id of the project as its title.
        crate::project_scope::context::run_in(id, || {
            let home = crate::factory::orchestrator::store::home(app.handle()).unwrap();
            crate::factory::intake::update(&home, |file| {
                file.requests.push(request(id));
                Ok(())
            })
        })
        .expect("a request");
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

// AME-FR-GPRQ, EXA-FR-KDUH: each token reaches the requests of its own project.
// With that project closed, the open one never answers in its place.
#[test]
fn a_connection_reaches_its_own_project_alone() {
    let two = two();
    let read = |token| two.text(token, "read_requests", json!({ "request_id": "r1" }));
    for (token, id) in IDS.iter().enumerate() {
        assert!(read(token).contains(id), "{}", read(token));
        assert!(!read(token).contains(IDS[1 - token]));
    }
    two.app.state::<ProjectScopes>().remove(IDS[0]);
    assert!(read(0).starts_with("Open the project one in Synthesis"), "{}", read(0));
    assert!(read(1).contains(IDS[1]));
}
