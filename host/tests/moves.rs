//! An author who moves a project to a host and back (`PMV-project-move.md`).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use synthesis_lib::environment::laptop::rehearsal::start;

mod support;
use support::folder_host::{package, repository, Ends, Host, Hosts};
use support::Laptop;

fn git(at: &str, args: &str) -> String {
    let identity = ["-c", "user.name=A", "-c", "user.email=a@example.com"];
    let done = std::process::Command::new("git")
        .args(identity)
        .args(args.split(' '))
        .current_dir(at)
        .output()
        .unwrap();
    assert!(done.status.success(), "git {args}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8_lossy(&done.stdout).trim().to_string()
}

/// A new project first gets the branch for its drafts.
async fn drafts_ready(laptop: &Laptop, project: &str) {
    let args = json!({ "projectId": project });
    for _ in 0..1000 {
        let status = laptop.ask("main", "get_synthesis_status", args.clone()).await;
        if status["sync"]["state"] != json!("unavailable") {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the drafts have no branch: {}", laptop.ask("main", "get_synthesis_status", args).await);
}

/// The drafts show when the branch for them is mounted, which comes after the open.
async fn until_drafts(laptop: &Laptop, project: &str, names: &[&str]) {
    let mut seen = Value::Null;
    for _ in 0..1000 {
        seen = laptop.ask("main", "list_drafts", json!({ "projectId": project })).await;
        if names.iter().all(|name| seen.to_string().contains(name)) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("{names:?} are not in {seen}");
}

/// Start a move and wait for its end.
async fn moved(
    laptop: &Laptop,
    project: &str,
    to: &str,
    more: Option<Value>,
    during: impl FnOnce(),
) -> Value {
    laptop.forget_events();
    let mut args = more.unwrap_or(json!({}));
    (args["project"], args["to"]) = (json!(project), json!(to));
    laptop.ask("main", "start_project_move", args).await;
    laptop
        .until_event("project-move-changed", |event| {
            let begun = event["done"].as_u64().is_some_and(|done| done > 0);
            begun || event["step"] == json!("open") || !event["failure"].is_null()
        })
        .await;
    during();
    laptop
        .until_event("project-move-changed", |event| {
            !event["opened"].is_null() || !event["failure"].is_null()
        })
        .await;
    laptop.ask("main", "get_project_move", json!({ "project": project })).await
}

// PMV-FR-JCIW, PMV-FR-CQNT, PMV-FR-NGVA, PMV-FR-NTAL, PMV-FR-INMO, PMV-FR-MUGP,
// PMV-FR-NEWP, PMV-FR-HILL, PMV-FR-VPTL, PMV-FR-IJQH, PMV-FR-LOAV, PMV-FR-FQKS, RNV-FR-ZDHX,
// PMV-FR-EMHX, RNC-FR-SKSW: a project with commits on no remote, an unshared draft, and a work
// stream goes to a host over a link that breaks, and comes back with the work of
// the host.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_moves_to_a_host_and_back() {
    let folder = tempfile::tempdir().unwrap();
    let packages = folder.path().join("packages");
    package(&packages);
    std::env::set_var("SYNTHESIS_HOST_PACKAGES", &packages);
    let host_at = |home: &str| {
        let host = Host {
            home: folder.path().join(home),
            reachable: AtomicBool::new(true),
            tunnels: Mutex::default(),
        };
        std::fs::create_dir_all(&host.home).unwrap();
        Arc::new(host)
    };
    let (host, second) = (host_at("h"), host_at("h2"));
    let _ends = (Ends(host.clone()), Ends(second.clone()));
    let own = repository(&folder.path().join("dev/widgets"));
    git(&own, "config user.name A");
    git(&own, "config user.email a@example.com");
    // More than one part.
    let mut noise = 1u32;
    let large: Vec<u8> = (0..9_000_000)
        .map(|_| {
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            noise as u8
        })
        .collect();
    std::fs::write(Path::new(&own).join("large.bin"), large).unwrap();
    git(&own, "add .");
    git(&own, "commit -qm Large");

    let laptop = Laptop::new(
        &folder.path().join("laptop"),
        Box::new(Hosts(vec![("h1", host.clone()), ("h2", second)])),
    );
    let input = json!({ "input": { "sshHost": "h1" } });
    let added = laptop.ask("other", "connect_environment", input).await;
    let id = added["environment"]["id"].as_str().unwrap_or_else(|| panic!("{added}")).to_string();
    laptop.ask("main", "open_project_at_path", json!({ "path": own, "projectId": own })).await;
    let here = |more: Value| {
        let mut args = json!({ "projectId": own });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        args
    };
    drafts_ready(&laptop, &own).await;
    let draft = here(json!({ "name": "Retries" }));
    laptop.ask("main", "create_draft", draft).await;
    let stream = laptop.ask("main", "create_work_stream", here(json!({ "name": "side" }))).await;

    // Work that is not committed stops the move.
    std::fs::write(Path::new(&own).join("new.txt"), "x").unwrap();
    let check = laptop.ask("main", "check_project_move", json!({ "project": own })).await;
    assert_eq!(check["blockers"][0]["kind"], json!("uncommitted"), "{check}");
    laptop.ask("main", "start_project_move", json!({ "project": own, "to": id })).await;
    laptop.until_event("project-move-changed", |e| e["failure"]["code"] == "move_blocked").await;
    git(&own, "add .");
    git(&own, "commit -qm New");
    let check = laptop.ask("main", "check_project_move", json!({ "project": own })).await;
    assert_eq!(check["blockers"], json!([]), "{check}");
    assert_eq!(check["goes"], json!({ "branches": 1, "drafts": 1, "streams": 1, "runs": 0 }));

    let head = git(&own, "rev-parse HEAD");
    let ended = moved(&laptop, &own, &id, None, || host.cut()).await;
    let there = ended["opened"]["project"].as_str().unwrap_or_else(|| panic!("{ended}"));
    let path = there.strip_prefix(&format!("remote://{id}")).unwrap().to_string();
    assert!(path.ends_with("/h/widgets"), "{path}");
    assert_eq!((git(&path, "rev-parse HEAD"), git(&path, "status --porcelain")), (head, "".into()));
    assert_eq!(git(&path, "config user.email"), "a@example.com");
    assert_eq!(git(&own, "status --porcelain"), "", "the copy here stays as it is");
    let found = laptop.ask("main", "find_laptop_copy", json!({ "project": there })).await;
    assert_eq!(found, json!(own));

    // The project goes on there, with the draft and the stream.
    laptop.ask("main", "close_project", here(json!({}))).await;
    laptop.ask("main", "open_project_at_path", json!({ "path": there, "projectId": there })).await;
    let far = json!({ "projectId": there });
    until_drafts(&laptop, there, &["Retries"]).await;
    let streams = laptop.ask("main", "list_work_streams", far.clone()).await;
    assert_eq!(streams[0]["stream"]["id"], stream["id"], "{streams}");
    let copy = streams[0]["stream"]["worktreePath"].as_str().unwrap();
    assert!(copy.contains(".synthesis-host") && Path::new(copy).join("large.bin").exists());

    // The way back brings the new work to the copy that is there.
    std::fs::write(Path::new(&path).join("host.txt"), "from the host").unwrap();
    git(&path, "add .");
    git(&path, "commit -qm Host");
    laptop.ask("main", "create_draft", json!({ "projectId": there, "name": "Second" })).await;
    let check = laptop.ask("main", "check_project_move", json!({ "project": there })).await;
    assert_eq!(check["laptopCopy"], json!({ "path": own, "behind": 1 }), "{check}");
    host.reachable.store(true, Ordering::SeqCst);
    let ended = moved(&laptop, there, "laptop", None, || ()).await;
    assert_eq!(ended["opened"]["project"], json!(own), "{ended}");
    assert_eq!(std::fs::read_to_string(Path::new(&own).join("host.txt")).unwrap(), "from the host");
    laptop.ask("main", "open_project_at_path", json!({ "path": own, "projectId": own })).await;
    until_drafts(&laptop, &own, &["Retries", "Second"]).await;

    // PMV-FR-CFOI, PMV-FR-INMO: new commits on both sides join in no copy, and the
    // move goes to a new folder.
    std::fs::write(Path::new(&path).join("host.txt"), "other").unwrap();
    git(&path, "commit -qam There");
    std::fs::write(Path::new(&own).join("new.txt"), "other").unwrap();
    git(&own, "commit -qam Here");
    let before = git(&path, "rev-parse HEAD");
    let ended = moved(&laptop, &own, &id, None, || ()).await;
    let differs = json!([{ "kind": "branch", "name": "main", "source": 1, "destination": 1 }]);
    assert_eq!(ended["failure"]["diverged"], differs, "{ended}");
    assert_eq!(ended["failure"]["copy"], json!(there), "{ended}");
    assert_eq!(git(&path, "rev-parse HEAD"), before);
    let again = Some(json!({ "newFolder": true }));
    let ended = moved(&laptop, &own, &id, again.clone(), || ()).await;
    assert_eq!(ended["opened"]["project"], json!(format!("remote://{id}{path}-2")), "{ended}");

    // PMV-FR-GSXS: a move that the author cancels leaves nothing there.
    std::fs::remove_dir_all(format!("{path}-2")).unwrap();
    let app = laptop.app.clone();
    let project = own.clone();
    let cancel = move || {
        let args = json!({ "project": project });
        drop(start(&app, "main", "cancel_project_move", args));
    };
    let ended = moved(&laptop, &own, &id, again, cancel).await;
    assert_eq!(ended["failure"]["code"], json!("move_cancelled"), "{ended}");
    assert!(!Path::new(&format!("{path}-2")).exists());

    // PMV-FR-TIBX: from one host to another one, through the laptop. No window shows
    // the project, and its host closed it.
    laptop
        .ask("main", "stop_environment_project", json!({ "environment": id, "project": path }))
        .await;
    let input = json!({ "input": { "sshHost": "h2" } });
    let added = laptop.ask("other", "connect_environment", input).await;
    let other = added["environment"]["id"].as_str().unwrap_or_else(|| panic!("{added}"));
    let ended = moved(&laptop, there, other, None, || ()).await;
    let next = ended["opened"]["project"].as_str().unwrap_or_else(|| panic!("{ended}"));
    let at = next.strip_prefix(&format!("remote://{other}")).unwrap_or_else(|| panic!("{next}"));
    assert!(at.ends_with("/h2/widgets"), "{at}");
    assert_eq!(git(at, "rev-parse HEAD"), before);
    assert_eq!(git(&own, "status --porcelain"), "");
}
