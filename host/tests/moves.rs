//! An author who moves a project to a host and back (`PMV-project-move.md`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use synthesis_lib::environment::laptop::rehearsal::start;

mod support;
use support::folder_host::{package, repository, Ends, Host, Hosts};
use support::{Laptop, LIMIT};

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

const MOVED: &str = "project-move-changed";

/// Ask until the answer is good. Only a failure waits for the limit.
async fn until(laptop: &Laptop, cmd: &str, project: &str, good: impl Fn(&Value) -> bool) {
    let ends = tokio::time::Instant::now() + LIMIT;
    loop {
        let answer = laptop.ask("main", cmd, json!({ "projectId": project })).await;
        if good(&answer) {
            return;
        }
        assert!(tokio::time::Instant::now() < ends, "{cmd}: {answer}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// The drafts show when the branch for them is mounted, which comes after the open.
async fn until_drafts(laptop: &Laptop, project: &str, names: &[&str]) {
    let has = |seen: &Value| names.iter().all(|name| seen.to_string().contains(name));
    until(laptop, "list_drafts", project, has).await;
}

/// Start a move and wait for its end. `more` are other arguments.
async fn moved(laptop: &Laptop, project: &str, to: &str, more: Option<Value>) -> Value {
    laptop.forget_events();
    let mut args = more.unwrap_or(json!({}));
    (args["project"], args["to"]) = (json!(project), json!(to));
    laptop.ask("main", "start_project_move", args).await;
    let is_end = |event: &Value| !event["opened"].is_null() || !event["failure"].is_null();
    laptop.until_event(MOVED, is_end).await;
    laptop.ask("main", "get_project_move", json!({ "project": project })).await
}

/// The files below `folder` that hold `text`. The program is left out: it is the same for
/// each author, and a debug build reads its hundreds of megabytes very slowly.
fn files_with(folder: &Path, text: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() && path.ends_with(".synthesis-host/bin") => {}
            Ok(kind) if kind.is_dir() => found.extend(files_with(&path, text)),
            Ok(kind) if kind.is_file() => {
                let bytes = std::fs::read(&path).unwrap_or_default();
                if bytes.windows(text.len()).any(|part| part == text.as_bytes()) {
                    found.push(path);
                }
            }
            _ => {}
        }
    }
    found
}

/// Bytes that no pack makes smaller.
fn noise(seed: u32, count: usize) -> Vec<u8> {
    let mut noise = seed;
    let next = |_| {
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        noise as u8
    };
    (0..count).map(next).collect()
}

const SECRET: &str = "t-mcp-SECRET-of-the-author";

// PMV-FR-JCIW, PMV-FR-NGVA, PMV-FR-HZLH, PMV-FR-ALGR, PMV-FR-NTAL, PMV-FR-INMO, PMV-FR-MUGP,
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
    // PMV-FR-HZLH: the remote has the first commits, and the host clones them. What is
    // on no remote has more than one part.
    let origin = folder.path().canonicalize().unwrap().join("origin.git");
    let origin = origin.to_string_lossy().into_owned();
    std::fs::write(Path::new(&own).join("known.bin"), noise(1, 6_000_000)).unwrap();
    git(&own, "add .");
    git(&own, "commit -qm Known");
    git(&own, &format!("init -q --bare {origin}"));
    git(&own, &format!("remote add origin file://{origin}"));
    git(&own, "push -q origin main");
    std::fs::write(Path::new(&own).join("large.bin"), noise(2, 9_000_000)).unwrap();
    git(&own, "add .");
    git(&own, "commit -qm Large");
    // The application itself shares the branch of the drafts.
    let refs = "for-each-ref --exclude=refs/heads/synthesis";
    let shared = git(&origin, refs);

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
    // A new project first gets the branch for its drafts.
    let is_ready = |status: &Value| status["sync"]["state"] != json!("unavailable");
    until(&laptop, "get_synthesis_status", &own, is_ready).await;
    let transport = json!({
        "kind": "stdio", "command": "none", "args": [], "cwd": null, "env": {}, "secretEnv": ["KEY"]
    });
    let server = json!({
        "id": "s1", "name": "search", "enabled": true, "disabledTools": [], "transport": transport
    });
    let server = here(json!({ "server": server, "scope": "personal_project" }));
    let server = laptop.ask("main", "save_mcp_server", server).await;
    let slot = server["secrets"][0]["slot"].clone();
    let secret = here(json!({ "id": server["id"], "slot": slot, "value": SECRET }));
    laptop.ask("main", "set_mcp_server_secret", secret).await;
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
    // The link breaks after the first part, and the host is away until the move says so.
    let has_part = |event: &Value| event["done"].as_u64().is_some_and(|done| done > 0);
    let (lost, back, home) = (host.clone(), host.clone(), host.home.clone());
    laptop.on_first(MOVED, has_part, move || {
        lost.reachable.store(false, Ordering::SeqCst);
        lost.cut();
        // PMV-FR-ALGR: the secret is in no file of the transfer.
        assert_eq!(files_with(&home, SECRET), Vec::<PathBuf>::new());
    });
    let waits = |event: &Value| event["waits"] == json!(true);
    laptop.on_first(MOVED, waits, move || back.reachable.store(true, Ordering::SeqCst));
    let ended = moved(&laptop, &own, &id, None).await;
    assert!(laptop.heard(MOVED, waits) > 0, "the move waited for the link");
    let total = laptop.heard(MOVED, |event| {
        event["step"] == json!("code") && event["total"].as_u64().is_some_and(|t| t > 12_000_000)
    });
    assert_eq!(total, 0, "the host had the commits of the remote");
    let there = ended["opened"]["project"].as_str().unwrap_or_else(|| panic!("{ended}"));
    let path = there.strip_prefix(&format!("remote://{id}")).unwrap().to_string();
    assert!(path.ends_with("/h/widgets"), "{path}");
    assert_eq!((git(&path, "rev-parse HEAD"), git(&path, "status --porcelain")), (head, "".into()));
    assert_eq!(git(&path, "config user.email"), "a@example.com");
    assert_eq!(git(&own, "status --porcelain"), "", "the copy here stays as it is");
    assert_eq!(git(&path, "remote get-url origin"), format!("file://{origin}"));
    assert_eq!(git(&origin, refs), shared, "a move pushes nothing");
    let found = laptop.ask("main", "find_laptop_copy", json!({ "project": there })).await;
    assert_eq!(found, json!(own));

    // The project goes on there, with the draft and the stream.
    laptop.ask("main", "close_project", here(json!({}))).await;
    laptop.ask("main", "open_project_at_path", json!({ "path": there, "projectId": there })).await;
    let far = json!({ "projectId": there });
    let servers = laptop.ask("main", "list_mcp_servers", far.clone()).await;
    let secret = json!([{ "slot": slot, "present": true }]);
    assert_eq!(servers[0]["secrets"], secret, "{servers}");
    assert_eq!(files_with(&host.home, SECRET), Vec::<PathBuf>::new(), "only encrypted");
    // PMV-FR-UYNM: the records of both sides name nothing of the author.
    for project in [&own, there] {
        let args = json!({ "projectId": project, "filter": {}, "cursor": null, "limit": 5000 });
        let page = laptop.ask("main", "query_logs", args).await;
        let records = page["records"].as_array().unwrap_or_else(|| panic!("{page}"));
        let of_move: Vec<_> =
            records.iter().filter(|r| r["message"].to_string().contains("move")).collect();
        for word in [SECRET, "widgets", "Retries"] {
            assert!(of_move.iter().all(|r| !r.to_string().contains(word)), "{word}: {of_move:?}");
        }
        assert!(records.iter().all(|record| !record.to_string().contains(SECRET)));
    }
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
    let ended = moved(&laptop, there, "laptop", None).await;
    assert_eq!(ended["opened"]["project"], json!(own), "{ended}");
    // No secret comes from a host, and the author reads that.
    let left = ended["opened"]["left"].to_string();
    assert!(left.contains("mcp_needs_secret"), "{left}");
    assert_eq!(std::fs::read_to_string(Path::new(&own).join("host.txt")).unwrap(), "from the host");
    laptop.ask("main", "open_project_at_path", json!({ "path": own, "projectId": own })).await;
    until_drafts(&laptop, &own, &["Retries", "Second"]).await;

    // CLH-FR-CDLH: each commit, draft, and stream there is here too now, although no
    // remote has them.
    let environment = synthesis_lib::environment::laptop::of(&laptop.app).environment(&id);
    let copies = json!({ "copies": synthesis_lib::project_move::copies_here(&laptop.app, &id) });
    let ends = tokio::time::Instant::now() + LIMIT;
    loop {
        // The host can still write its drafts to their branch.
        let work = environment.ask("check_environment_work", copies.clone()).await.unwrap();
        if (&work["known"], &work["projects"]) == (&json!(true), &json!([])) {
            break;
        }
        assert!(tokio::time::Instant::now() < ends, "{work}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    std::fs::write(Path::new(&path).join("side.txt"), "x").unwrap();
    let work = environment.ask("check_environment_work", copies).await.unwrap();
    assert_eq!(work["projects"][0]["uncommitted"], json!(1), "{work}");
    // With no copy on the laptop, the host has the only one.
    let work = environment.ask("check_environment_work", json!({})).await.unwrap();
    assert!(work["projects"][0]["commits"].as_u64() > Some(0), "{work}");
    std::fs::remove_file(Path::new(&path).join("side.txt")).unwrap();

    // PMV-FR-MUGP: the copy there has work that is not committed.
    std::fs::write(Path::new(&path).join("wip.txt"), "mine").unwrap();
    let ended = moved(&laptop, &own, &id, None).await;
    let failure = &ended["failure"];
    let named = (&failure["code"], &failure["copy"]);
    assert_eq!(named, (&json!("move_blocked"), &json!(there)), "{ended}");
    assert_eq!(failure["blockers"][0]["kind"], json!("uncommitted"), "{ended}");
    std::fs::remove_file(Path::new(&path).join("wip.txt")).unwrap();

    // PMV-FR-CFOI, PMV-FR-INMO: new commits on both sides join in no copy, and the
    // move goes to a new folder.
    std::fs::write(Path::new(&path).join("host.txt"), "other").unwrap();
    git(&path, "commit -qam There");
    std::fs::write(Path::new(&own).join("new.txt"), "other").unwrap();
    git(&own, "commit -qam Here");
    let before = git(&path, "rev-parse HEAD");
    let ended = moved(&laptop, &own, &id, None).await;
    let differs = json!([{ "kind": "branch", "name": "main", "source": 1, "destination": 1 }]);
    assert_eq!(ended["failure"]["diverged"], differs, "{ended}");
    assert_eq!(ended["failure"]["copy"], json!(there), "{ended}");
    assert_eq!(git(&path, "rev-parse HEAD"), before);
    let again = Some(json!({ "newFolder": true }));
    let ended = moved(&laptop, &own, &id, again.clone()).await;
    assert_eq!(ended["opened"]["project"], json!(format!("remote://{id}{path}-2")), "{ended}");

    // PMV-FR-GSXS: a move that the author cancels leaves nothing there.
    let folders = |path: &str| {
        let home = Path::new(path).parent().unwrap().read_dir().unwrap().flatten();
        let mut names: Vec<_> = home.map(|entry| entry.file_name()).collect();
        names.sort();
        names
    };
    let before_cancel = folders(&path);
    let (app, project) = (laptop.app.clone(), own.clone());
    laptop.on_first(MOVED, has_part, move || {
        drop(start(&app, "main", "cancel_project_move", json!({ "project": project })));
    });
    let ended = moved(&laptop, &own, &id, again).await;
    assert_eq!(ended["failure"]["code"], json!("move_cancelled"), "{ended}");
    assert_eq!(folders(&path), before_cancel);

    // PMV-FR-TIBX: from one host to another one, through the laptop. No window shows
    // the project, and its host closed it.
    laptop
        .ask("main", "stop_environment_project", json!({ "environment": id, "project": path }))
        .await;
    let input = json!({ "input": { "sshHost": "h2" } });
    let added = laptop.ask("other", "connect_environment", input).await;
    let other = added["environment"]["id"].as_str().unwrap_or_else(|| panic!("{added}"));
    let ended = moved(&laptop, there, other, None).await;
    let next = ended["opened"]["project"].as_str().unwrap_or_else(|| panic!("{ended}"));
    let at = next.strip_prefix(&format!("remote://{other}")).unwrap_or_else(|| panic!("{next}"));
    assert!(at.ends_with("/h2/widgets"), "{at}");
    assert_eq!(git(at, "rev-parse HEAD"), before);
    assert_eq!(git(&own, "status --porcelain"), "");
}
