//! EAC-FR-26, EAC-FR-QMVT — how long the removal of a container is asked for,
//! and what each answer of the runtime counts as. The clock of each test is
//! paused, so no test waits.

use std::collections::VecDeque;

use super::super::launch_outcome::{remove_confirmed, REMOVE_IN_PROGRESS_BOUND};
use super::super::live_containers::{remove_all, LiveContainers, EXIT_REMOVAL_BOUND};
use super::*;

type Answer = Result<ContainerRemoval, RuntimeError>;

const GONE: Answer = Ok(ContainerRemoval::Gone);
const IN_PROGRESS: Answer = Ok(ContainerRemoval::InProgress);
const REFUSED: Answer = Err(RuntimeError::Unavailable);

/// A runtime that answers its removals in the order of `script`, and then
/// `last` for each one after it.
struct Removals {
    script: StdMutex<VecDeque<Answer>>,
    last: Answer,
    asked: StdMutex<usize>,
}

impl Removals {
    fn new(script: Vec<Answer>, last: Answer) -> Arc<Self> {
        Arc::new(Self { script: StdMutex::new(script.into()), last, asked: StdMutex::new(0) })
    }

    fn asked(&self) -> usize {
        *self.asked.lock().unwrap()
    }
}

impl DockerRuntime for Removals {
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
    fn remove_container<'a>(&'a self, _name: &'a str) -> BoxFuture<'a, Answer> {
        *self.asked.lock().unwrap() += 1;
        let answer = self.script.lock().unwrap().pop_front().unwrap_or_else(|| self.last.clone());
        Box::pin(async move { answer })
    }
}

// EAC-FR-QMVT: a removal that takes longer than the three attempts of a
// refusal is waited for, and is then confirmed.
#[tokio::test(start_paused = true)]
async fn a_removal_in_progress_is_waited_for_until_the_container_is_gone() {
    let runtime = Removals::new(vec![IN_PROGRESS; 10], GONE);
    let started = tokio::time::Instant::now();
    assert!(remove_confirmed(&Silent, runtime.as_ref(), "synthesis-agent-slow").await);
    assert_eq!(runtime.asked(), 11);
    assert_eq!(started.elapsed(), Duration::from_secs(5), "asked again each 500 ms");
}

// EAC-FR-QMVT: a container that still exists when the time ends is not
// confirmed removed.
#[tokio::test(start_paused = true)]
async fn a_removal_that_never_ends_is_not_confirmed() {
    let runtime = Removals::new(Vec::new(), IN_PROGRESS);
    let started = tokio::time::Instant::now();
    assert!(!remove_confirmed(&Silent, runtime.as_ref(), "synthesis-agent-stuck").await);
    assert_eq!(REMOVE_IN_PROGRESS_BOUND, Duration::from_secs(30));
    assert_eq!(started.elapsed(), REMOVE_IN_PROGRESS_BOUND);
    assert_eq!(runtime.asked(), 61, "once at the start and each 500 ms after it");
}

// EAC-FR-QMVT: an answer that the removal is in progress is no refusal, so it
// spends none of the attempts, and the third refusal ends the removal.
#[tokio::test(start_paused = true)]
async fn only_a_refusal_spends_an_attempt() {
    let runtime = Removals::new(vec![REFUSED, IN_PROGRESS, IN_PROGRESS, REFUSED], GONE);
    assert!(remove_confirmed(&Silent, runtime.as_ref(), "synthesis-agent-mixed").await);
    assert_eq!(runtime.asked(), 5);

    let runtime = Removals::new(vec![REFUSED, IN_PROGRESS, REFUSED, REFUSED], GONE);
    assert!(!remove_confirmed(&Silent, runtime.as_ref(), "synthesis-agent-refused").await);
    assert_eq!(runtime.asked(), 4);
}

// EAC-FR-XPCH, EAC-FR-QMVT: the bound of the exit holds also for a removal
// that is in progress, and one that ends inside it is confirmed.
#[tokio::test(start_paused = true)]
async fn the_exit_does_not_wait_longer_than_its_own_bound() {
    let live = LiveContainers::default();
    assert!(live.register("synthesis-agent-slow", Removals::new(vec![IN_PROGRESS; 5], GONE)));
    assert!(live.register("synthesis-agent-stuck", Removals::new(Vec::new(), IN_PROGRESS)));
    let started = tokio::time::Instant::now();
    let failed = remove_all(&Silent, &live, EXIT_REMOVAL_BOUND).await;
    assert_eq!(failed, ["synthesis-agent-stuck"]);
    assert_eq!(started.elapsed(), EXIT_REMOVAL_BOUND);
}

// EAC-FR-26, EAC-FR-QMVT: the same reading in Docker Engine mode, where the
// daemon answers with a status code.
#[test]
fn the_engine_answers_gone_in_progress_or_refused() {
    use super::super::runtime::refused_removal;
    let in_progress = "removal of container synthesis-x is already in progress";
    assert_eq!(refused_removal(404, "No such container: synthesis-x".into()), GONE);
    assert_eq!(refused_removal(409, in_progress.into()), IN_PROGRESS);
    for (status, message) in [(409, "the container is paused"), (500, in_progress)] {
        assert_eq!(
            refused_removal(status, message.into()),
            Err(RuntimeError::LaunchFailed(message.to_string()))
        );
    }
}
