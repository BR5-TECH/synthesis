//! Requests for more input, and files in both directions.

use std::sync::atomic::{AtomicUsize, Ordering};

use base64::Engine as _;

use super::*;
use crate::delegation::remote::NotKept;
use crate::remote_delegation::commands::save_to;
use crate::remote_delegation::files::{MAX_RETURNED_BYTES, MAX_RETURNED_FILES};
use crate::remote_delegation::jobs::WaitMode;

fn never() -> bool {
    false
}

// RDG-FR-CWLT, RDG-FR-BIVT, RDG-FR-TFNA, RDG-FR-QHMS: a request for input
// settles with the question. The answer goes to the same task and context, and
// an ask-first agent asks for approval again. An answer whose connection is lost
// is not sent again, and the task is read.
#[test]
fn a_request_for_input_is_answered_in_the_same_task() {
    for (streaming, lost) in [(false, false), (false, true), (true, true)] {
        let sends = Arc::new(AtomicUsize::new(0));
        let card = Card { binding: "HTTP+JSON", streaming };
        let server = agent_server(card, move |_, request| {
            if request.method == "GET" {
                return Reply::Json(done("2026"));
            }
            let reply = |task: Value| match streaming {
                true => Reply::Events(vec![json!({ "task": task })]),
                false => Reply::Json(json!({ "task": task })),
            };
            if sends.fetch_add(1, Ordering::SeqCst) == 0 {
                let mut asking = task("TASK_STATE_INPUT_REQUIRED");
                asking["status"]["message"] = json!({ "parts": [{ "text": "Which year?" }] });
                return reply(asking);
            }
            match lost {
                true => Reply::Hangup,
                false => reply(done("2026")),
            }
        });
        let bench = Bench::new(&server, Approval::Ask);
        let at = bench.start("b");
        bench.jobs.decide(&at, true).unwrap();
        let waited = bench.jobs.wait(std::slice::from_ref(&at), WaitMode::Wait, NO_LIMIT, &never);
        assert_eq!(waited[0].1.state, DelegatedTaskState::InputRequired);
        assert_eq!(waited[0].1.remote.as_ref().unwrap().question.as_deref(), Some("Which year?"));
        assert_eq!(bench.jobs.input_required("talk").len(), 1);
        bench.jobs.set_report_comment(std::slice::from_ref(&at), "comment-1");

        let message = draft::message("This year.".into(), &[], Approval::Ask);
        bench.jobs.answer(&at, message, Vec::new()).unwrap();
        assert_eq!(bench.task().state, DelegatedTaskState::AwaitingApproval);
        assert_eq!(server.calls().len(), 1);
        // A restart now still needs the question, and the next end a new report.
        let waiting = bench.task().remote.unwrap();
        assert_eq!(waiting.question.as_deref(), Some("Which year?"));
        assert_eq!(waiting.protocol.unwrap().report_comment_id, None);
        bench.jobs.decide(&at, true).unwrap();
        let waited = bench.jobs.wait(&[at], WaitMode::Wait, NO_LIMIT, &never);
        assert_eq!(waited[0].1.result.as_deref(), Some("2026"), "{streaming} {lost}");
        let mut sent = server.requests();
        sent.retain(|r| r.name().starts_with("POST /a2a/message"));
        assert_eq!(sent.len(), 2, "{streaming} {lost}");
        assert_eq!(sent[1].message()["taskId"], "r1");
        assert_eq!(sent[1].message()["contextId"], "c1");
    }
}

// RDG-FR-CNAY, RDG-FR-EKQR, RDG-FR-PIKV, RDG-FR-BZOE, RDG-FR-HSRA,
// RDG-FR-UVCM, RDG-FR-WNXJ: a selected file goes out with the bytes that were
// read. A returned file is in the project only after the author saves it.
#[test]
fn a_returned_file_reaches_the_project_only_when_saved() {
    let raw = base64::engine::general_purpose::STANDARD.encode("raw text");
    // A second server is another origin, which the author did not trust.
    let other = MockServer::start(|_, _| Reply::Bytes(b"elsewhere".to_vec()));
    let outside = format!("{}/out.pdf", other.url);
    // `0.0.0.0` reaches the same server and is not a loopback host.
    let plain_origin = other.url.replace("127.0.0.1", "0.0.0.0");
    let plain = format!("{plain_origin}/plain.pdf");
    let server = agent_server(REST, move |base, request| match request.path.as_str() {
        "/files/data.bin" => Reply::Bytes(vec![0, 1, 2]),
        _ => {
            let mut answer = done("see files");
            answer["artifacts"][0]["parts"] = json!([
                { "raw": raw, "filename": "../note.txt", "mediaType": "text/plain" },
                { "url": format!("{base}/files/data.bin") },
                { "url": outside, "filename": "out.pdf" },
                { "url": plain, "filename": "plain.pdf" },
            ]);
            Reply::Json(json!({ "task": answer }))
        }
    });
    let bench = Bench::new(&server, Approval::Auto);
    git2::Repository::init(bench.world.project.path()).unwrap();
    let root = bench.world.root();
    root.write_text_atomic("brief.md", "from the project").unwrap();
    let files = crate::remote_delegation::files::select(
        &root,
        &["brief.md".into()],
        &["text/plain".into()],
    )
    .unwrap();
    root.write_text_atomic("brief.md", "changed after the read").unwrap();
    let record = bench.record("b", &files);
    bench.jobs.start(bench.world.store(), bench.host.clone(), record, vec![files]).unwrap();
    let at = TaskRef::new("d1", "d1-1");
    let waited = bench.jobs.wait(&[at], WaitMode::Wait, NO_LIMIT, &never);

    let sent = server.requests();
    let part =
        &sent.iter().find(|r| r.name() == "POST /a2a/message:send").unwrap().message()["parts"][1];
    assert_eq!(part["filename"], "brief.md");
    let bytes = base64::engine::general_purpose::STANDARD.decode(part["raw"].as_str().unwrap());
    assert_eq!(bytes.unwrap(), b"from the project");

    let task = &waited[0].1;
    let returned: Vec<_> = task
        .remote
        .as_ref()
        .unwrap()
        .files
        .iter()
        .map(|f| (f.name.as_str(), f.size, f.host.as_deref()))
        .collect();
    assert_eq!(
        returned,
        [
            ("note.txt", Some(8), None),
            ("data.bin", Some(3), None),
            ("out.pdf", None, Some("127.0.0.1")),
            ("plain.pdf", None, Some("0.0.0.0")),
        ]
    );
    let store = bench.world.store();
    let text = crate::remote_delegation::files::text_of_files(
        &store,
        "talk",
        "d1-1",
        &task.remote.as_ref().unwrap().files,
    );
    assert_eq!(text, "\n\nFile note.txt:\nraw text");
    assert!(!root.exists("note.txt"));

    let record = bench.jobs.get("d1").unwrap();
    let destination = bench.world.project.path().join("saved.txt");
    let save = |file: &str| {
        let token = |address: &str, url: &str| bench.host.token(address, url);
        let to = destination.to_string_lossy();
        save_to(&store, &root, &record, "d1-1", file, &to, token)
    };
    save("f1").unwrap();
    assert_eq!(root.read_text("saved.txt").unwrap(), "raw text");
    // RDG-FR-UVCM: a file of another origin is fetched at the save alone, and
    // with no token.
    assert!(other.requests().is_empty());
    save("f3").unwrap();
    assert_eq!(root.read_text("saved.txt").unwrap(), "elsewhere");
    assert_eq!(other.requests()[0].authorization, None);
    // RDG-FR-UVCM: over plain HTTP, only from an origin that is trusted.
    assert_eq!(save("f4"), Err("fetch_failed".to_string()));
    assert_eq!(other.requests().len(), 1);
    let context = bench.world.context();
    let address = context.addresses().unwrap().remove(0);
    context.trust(&address.id, &address.url, Some(&plain_origin)).unwrap();
    save("f4").unwrap();
    assert_eq!(other.requests().len(), 2);
    assert_eq!(save("f9"), Err("file_not_found".to_string()));
}

// RDG-FR-PIKV: a returned file in the JSON of a JSON-RPC answer is kept also
// where the answer is larger than the limit of an implementation run.
#[test]
fn a_large_returned_file_arrives_over_json_rpc() {
    const SIZE: usize = 13 * 1024 * 1024;
    let raw = base64::engine::general_purpose::STANDARD.encode(vec![7u8; SIZE]);
    for streaming in [false, true] {
        let mut answer = done("see the file");
        answer["artifacts"][0]["parts"] = json!([{ "raw": raw, "filename": "large.bin" }]);
        let card = Card { binding: "JSONRPC", streaming };
        let server = agent_server(card, move |_, _| {
            let answer = json!({ "task": answer });
            if streaming {
                Reply::Events(vec![answer])
            } else {
                Reply::Json(answer)
            }
        });
        let bench = Bench::new(&server, Approval::Auto);
        let at = bench.start("b");
        let waited = bench.jobs.wait(&[at], WaitMode::Wait, NO_LIMIT, &never);
        let task = &waited[0].1;
        let sizes: Vec<_> = task.remote.as_ref().unwrap().files.iter().map(|f| f.size).collect();
        assert_eq!(sizes, [Some(SIZE as u64)], "{streaming}");
    }
}

// RDG-FR-ODDD, RDG-FR-PIKV: each returned file that is not kept is counted by
// its reason.
#[test]
fn each_returned_file_that_is_not_kept_is_counted() {
    let large = vec![0u8; MAX_RETURNED_BYTES as usize + 1];
    let large = base64::engine::general_purpose::STANDARD.encode(large);
    let parts = vec![
        json!({ "raw": "not base64!" }),
        json!({ "url": "data:text/plain,x" }),
        json!({ "raw": large }),
    ];
    let server = agent_server(REST, move |base, request| {
        if request.path == "/files/big.bin" {
            return Reply::Bytes(vec![0u8; MAX_RETURNED_BYTES as usize + 1]);
        }
        let mut parts = parts.clone();
        parts.push(json!({ "url": format!("{base}/files/big.bin") }));
        parts.extend((0..MAX_RETURNED_FILES + 2).map(|_| json!({ "raw": "aGk=" })));
        let mut answer = done("see the files");
        answer["artifacts"][0]["parts"] = json!(parts);
        Reply::Json(json!({ "task": answer }))
    });
    let bench = Bench::new(&server, Approval::Auto);
    let at = bench.start("b");
    let waited = bench.jobs.wait(&[at], WaitMode::Wait, NO_LIMIT, &never);
    let remote = waited[0].1.remote.as_ref().unwrap();
    assert_eq!(remote.files.len(), MAX_RETURNED_FILES);
    assert_eq!(remote.not_kept, NotKept { too_large: 2, unreadable: 2, over_limit: 2 });
    assert_eq!(bench.host.events.lock().unwrap().not_kept, [6]);
}
