use std::collections::HashMap;
use std::sync::Mutex;

use super::*;
use crate::logging::BufferState;
use crate::tools::agent_exec::runtime::{BoxFuture, RuntimeOutcome};

#[derive(Clone)]
struct Silent;
impl LogSink for Silent {
    fn publish(&self, _state: &BufferState) {}
}

/// How the fake runtime answers a removal of one container.
#[derive(Clone, Copy)]
enum Answer {
    Removed,
    Refused,
    NeverAnswers,
}

/// A runtime that only removes containers, each as `answers` says.
struct Removing {
    answers: HashMap<String, Answer>,
    asked: Mutex<Vec<String>>,
}

impl Removing {
    fn new(answers: &[(&str, Answer)]) -> Arc<Self> {
        Arc::new(Self {
            answers: answers.iter().map(|(n, a)| (n.to_string(), *a)).collect(),
            asked: Mutex::new(Vec::new()),
        })
    }

    fn asked(&self) -> Vec<String> {
        let mut asked = self.asked.lock().unwrap().clone();
        asked.sort();
        asked.dedup();
        asked
    }
}

impl DockerRuntime for Removing {
    fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>> {
        Box::pin(async { Ok(()) })
    }
    fn has_image<'a>(&'a self, _image: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>> {
        Box::pin(async { Ok(true) })
    }
    fn run<'a>(
        &'a self,
        _request: RunRequest<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
        Box::pin(async { Err(RuntimeError::Unavailable) })
    }
    fn remove_container<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<runtime::ContainerRemoval, RuntimeError>> {
        self.asked.lock().unwrap().push(name.to_string());
        let answer = self.answers.get(name).copied().unwrap_or(Answer::Removed);
        Box::pin(async move {
            match answer {
                Answer::Removed => Ok(runtime::ContainerRemoval::Gone),
                Answer::Refused => Err(RuntimeError::LaunchFailed("refused".to_string())),
                Answer::NeverAnswers => std::future::pending().await,
            }
        })
    }
}

// EAC-FR-XPCH: a container stays live from its registration until its removal
// is confirmed; a container whose removal failed stays for the exit.
#[test]
fn a_container_is_live_until_its_removal_is_confirmed() {
    let live = LiveContainers::default();
    let runtime = Removing::new(&[]);
    assert!(live.register("synthesis-agent-a", runtime.clone()));
    assert!(live.register("synthesis-agent-b", runtime));
    let mut names = live.names();
    names.sort();
    assert_eq!(names, ["synthesis-agent-a", "synthesis-agent-b"]);

    live.removed("synthesis-agent-a");
    assert_eq!(live.names(), ["synthesis-agent-b"]);
    // A name that is not live changes nothing.
    live.removed("synthesis-agent-zz");
    assert_eq!(live.names(), ["synthesis-agent-b"]);
}

// EAC-FR-KCVM: after the exit removal started, the registry takes no new
// container, and the exit has nothing more to remove.
#[tokio::test(start_paused = true)]
async fn after_the_exit_removal_no_container_registers() {
    let live = LiveContainers::default();
    let runtime = Removing::new(&[]);
    assert!(live.register("synthesis-agent-before", runtime.clone()));

    assert!(remove_all(&Silent, &live, EXIT_REMOVAL_BOUND).await.is_empty());

    assert!(!live.register("synthesis-agent-after", runtime.clone()), "refused after exit");
    assert!(live.names().is_empty());
    assert!(remove_all(&Silent, &live, EXIT_REMOVAL_BOUND).await.is_empty());
    assert_eq!(runtime.asked(), ["synthesis-agent-before"], "the late one was never asked");
}

// EAC-FR-KCVM: the registry closes also where the exit found it empty.
#[tokio::test(start_paused = true)]
async fn an_empty_exit_closes_the_registry_too() {
    let live = LiveContainers::default();
    assert!(remove_all(&Silent, &live, EXIT_REMOVAL_BOUND).await.is_empty());
    assert!(!live.register("synthesis-agent-late", Removing::new(&[])));
}

// EAC-FR-XPCH, EAC-FR-26: at exit, every live container is removed through the
// runtime that created it, and the registry is then empty.
#[tokio::test(start_paused = true)]
async fn the_exit_removes_every_live_container_through_its_own_runtime() {
    let live = LiveContainers::default();
    let first = Removing::new(&[]);
    let second = Removing::new(&[]);
    assert!(live.register("synthesis-agent-a", first.clone()));
    assert!(live.register("synthesis-agent-b", second.clone()));

    let failed = remove_all(&Silent, &live, EXIT_REMOVAL_BOUND).await;

    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(first.asked(), ["synthesis-agent-a"]);
    assert_eq!(second.asked(), ["synthesis-agent-b"]);
    assert!(live.names().is_empty());
}

// EAC-FR-XPCH: a removal that the runtime refuses is named as failed, and does
// not stop the removal of the others.
#[tokio::test(start_paused = true)]
async fn a_refused_removal_is_named_and_the_others_still_go() {
    let live = LiveContainers::default();
    let runtime = Removing::new(&[("synthesis-agent-bad", Answer::Refused)]);
    // RNV-FR-STRT: the next service hears of the one that stays.
    let told: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
    let hears = told.clone();
    live.tell_names(Box::new(move |names| hears.lock().unwrap().push(names)));
    assert!(live.register("synthesis-agent-bad", runtime.clone()));
    assert!(live.register("synthesis-agent-good", runtime.clone()));

    let failed = remove_all(&Silent, &live, EXIT_REMOVAL_BOUND).await;

    assert_eq!(failed, ["synthesis-agent-bad"]);
    let told: Vec<usize> = told.lock().unwrap().iter().map(Vec::len).collect();
    assert_eq!(told, [1, 2, 1]);
    assert_eq!(runtime.asked(), ["synthesis-agent-bad", "synthesis-agent-good"]);
}

// EAC-FR-XPCH: a runtime that never answers cannot hold the exit past the one
// bound; the removals run at the same time, so the bound is not per container.
#[tokio::test(start_paused = true)]
async fn a_runtime_that_never_answers_cannot_hold_the_exit_past_the_bound() {
    let live = LiveContainers::default();
    let hung = Removing::new(&[
        ("synthesis-agent-a", Answer::NeverAnswers),
        ("synthesis-agent-b", Answer::NeverAnswers),
    ]);
    assert!(live.register("synthesis-agent-a", hung.clone()));
    assert!(live.register("synthesis-agent-b", hung.clone()));

    let started = tokio::time::Instant::now();
    let mut failed = remove_all(&Silent, &live, EXIT_REMOVAL_BOUND).await;
    failed.sort();

    assert_eq!(started.elapsed(), EXIT_REMOVAL_BOUND);
    assert_eq!(failed, ["synthesis-agent-a", "synthesis-agent-b"]);
    assert_eq!(hung.asked(), ["synthesis-agent-a", "synthesis-agent-b"], "both were asked at once");
}

// EAC-FR-XPCH: with no live container, the exit asks the runtime nothing.
#[tokio::test(start_paused = true)]
async fn with_no_live_container_the_exit_does_nothing() {
    let live = LiveContainers::default();
    assert!(remove_all(&Silent, &live, EXIT_REMOVAL_BOUND).await.is_empty());
}

// EAC-FR-XPCH: when the bound passes, only the removals that did not confirm
// are failed. A removal that confirmed before the bound is not named.
#[tokio::test(start_paused = true)]
async fn a_bound_that_passes_names_only_the_removals_that_did_not_confirm() {
    let live = LiveContainers::default();
    let runtime = Removing::new(&[
        ("synthesis-agent-mixed-done", Answer::Removed),
        ("synthesis-agent-mixed-hung", Answer::NeverAnswers),
    ]);
    assert!(live.register("synthesis-agent-mixed-done", runtime.clone()));
    assert!(live.register("synthesis-agent-mixed-hung", runtime.clone()));

    let failed = remove_all(&Silent, &live, EXIT_REMOVAL_BOUND).await;

    assert_eq!(failed, ["synthesis-agent-mixed-hung"]);
    assert!(errors_naming("synthesis-agent-mixed-done").is_empty());
    assert_eq!(errors_naming("synthesis-agent-mixed-hung").len(), 1);
}

/// The ERROR records of the exit removal that name `container`.
fn errors_naming(container: &str) -> Vec<crate::logging::LogRecord> {
    exit_records()
        .into_iter()
        .filter(|record| {
            record.level == crate::logging::LogLevel::Error
                && record.message == "agent container could not be removed before exit"
                && record.fields.get("container").and_then(|v| v.as_str()) == Some(container)
        })
        .collect()
}

fn exit_records() -> Vec<crate::logging::LogRecord> {
    crate::logging::LogBuffer::query(
        super::super::log_buffer(),
        &crate::logging::LogFilter::default(),
        None,
        20_000,
    )
    .expect("query")
    .records
}

// EAC-FR-XPCH, EAC-FR-29: each container whose removal failed is one ERROR
// record that names it, and one INFO record gives the counts.
#[tokio::test(start_paused = true)]
async fn each_failed_removal_is_one_error_that_names_the_container() {
    let live = LiveContainers::default();
    let runtime = Removing::new(&[
        ("synthesis-agent-records-bad", Answer::Refused),
        ("synthesis-agent-records-good", Answer::Removed),
    ]);
    assert!(live.register("synthesis-agent-records-bad", runtime.clone()));
    assert!(live.register("synthesis-agent-records-good", runtime));

    remove_all(&Silent, &live, EXIT_REMOVAL_BOUND).await;

    assert_eq!(errors_naming("synthesis-agent-records-bad").len(), 1);
    assert!(errors_naming("synthesis-agent-records-good").is_empty());
    let counts = exit_records()
        .into_iter()
        .filter(|record| {
            record.level == crate::logging::LogLevel::Info
                && record.message == "agent containers removed before exit"
        })
        .any(|record| {
            record.fields.get("containers").and_then(|v| v.as_i64()) == Some(2)
                && record.fields.get("failed").and_then(|v| v.as_i64()) == Some(1)
        });
    assert!(counts, "one INFO record gives 2 containers and 1 failed");
}

// EAC-FR-XPCH, EAC-FR-KCVM: with an empty registry, the exit removes nothing
// and writes no removal record, and it still closes the registry: a launch
// that comes after it is refused and records nothing.
#[test]
fn the_exit_with_an_empty_registry_removes_nothing_and_closes_the_registry() {
    use tauri::Manager as _;
    // nextest runs each test in a process of its own, so this registry holds
    // nothing that another test put there.
    assert!(production().names().is_empty());
    let app = tauri::test::mock_app();

    remove_all_before_exit(app.app_handle());

    assert!(exit_records()
        .iter()
        .all(|record| record.message != "agent containers removed before exit"));
    let late = Removing::new(&[("late", Answer::Removed)]);
    assert!(!production().register("late", late.clone()), "the exit closed the registry");
    assert!(production().names().is_empty());
    assert!(late.asked().is_empty(), "no runtime is asked anything");
}

/// The block that opens at the first `{` after the end of `marker` in `source`,
/// braces included.
fn block_after<'s>(source: &'s str, marker: &str) -> &'s str {
    let start = source.find(marker).unwrap_or_else(|| panic!("`{marker}` is in the source"));
    let after = start + marker.len();
    let open = after + source[after..].find('{').expect("a block after the marker");
    let mut depth = 0usize;
    for (offset, c) in source[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &source[open..=open + offset];
                }
            }
            _ => {}
        }
    }
    panic!("the block after `{marker}` closes");
}

// EAC-FR-ABHG, EAC-FR-XPCH, SNV-FR-YCAR: both exit paths stop every sandbox VM,
// remove every agent container, and end the remote VMs with no work: the exit through the exit gate (`finish_exit_for`)
// and the `ExitRequested` arm of the run loop, which also sees an exit that did
// not pass through the gate.
#[test]
fn both_exit_paths_stop_the_sandboxes_and_remove_the_containers() {
    const MENU_EXIT: &str = include_str!("../../menu/exit.rs");
    const LIB: &str = include_str!("../../lib.rs");
    let paths = [
        ("menu/exit.rs", block_after(MENU_EXIT, "fn end_work")),
        ("lib.rs", block_after(LIB, "tauri::RunEvent::ExitRequested { api, code, .. }")),
    ];
    for (file, body) in paths {
        for call in
            ["stop_all_before_exit(app)", "remove_all_before_exit(app)", "quit::before_exit(app"]
        {
            assert_eq!(
                body.matches(call).count(),
                1,
                "{file} calls `{call}` once on its exit path"
            );
        }
    }
    // SNV-FR-YCAR: a cancel of the question keeps the application as it is.
    let at = |body: &str, call: &str| body.find(call).expect(call);
    let gate = block_after(MENU_EXIT, "fn finish_exit_for");
    assert!(at(gate, "quit::ask(app)") < at(gate, "end_work(app, busy)"));
    let work = paths[0].1;
    assert!(at(work, "shut_down_projects(app)") < at(work, "quit::before_exit(app"));
}
