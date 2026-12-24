//! The agent containers of the service, in a file (RNV-FR-STRT). A service that
//! ends with no time to remove them leaves them to the next one.

use std::future::Future;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use super::home::Home;

const FILE: &str = "containers.json";
/// Docker of a host that starts can come after the service.
const PAUSE: Duration = Duration::from_secs(2);
const TRIES: u32 = 60;

#[derive(Default)]
struct Names {
    /// Those of an earlier service.
    left: Vec<String>,
    live: Vec<String>,
}

pub struct Containers {
    home: Home,
    names: Mutex<Names>,
}

impl Containers {
    pub fn open(home: Home) -> Self {
        let left = home.read_json(FILE);
        Self { home, names: Mutex::new(Names { left, live: Vec::new() }) }
    }

    fn names(&self) -> MutexGuard<'_, Names> {
        self.names.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn change(&self, change: impl FnOnce(&mut Names)) -> Result<(), String> {
        let mut names = self.names();
        change(&mut names);
        let all: Vec<&String> = names.left.iter().chain(&names.live).collect();
        self.home.write_json(FILE, &all)
    }

    /// The containers that this service has now.
    pub fn keep(&self, live: Vec<String>) -> Result<(), String> {
        self.change(|names| names.live = live)
    }

    /// Whether an earlier service left some.
    pub fn has_left(&self) -> bool {
        !self.names().left.is_empty()
    }

    /// Wait for Docker, and remove what an earlier service left. `remove` tells
    /// whether Docker answers, and the names that are not gone. The answer is
    /// whether all of them are.
    pub async fn remove_left<F: Future<Output = (bool, Vec<String>)>>(
        &self,
        remove: impl Fn(Vec<String>) -> F,
    ) -> bool {
        let mut left = self.names().left.clone();
        for again in 0..TRIES {
            if again > 0 {
                tokio::time::sleep(PAUSE).await;
            }
            let answers;
            (answers, left) = remove(left).await;
            // One that is gone is told at once, for a service that ends here.
            let _ = self.change(|names| names.left.clone_from(&left));
            if answers && left.is_empty() {
                break;
            }
        }
        left.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    // RNV-FR-STRT: the next service removes what an earlier one left, and waits
    // for Docker for 2 minutes. What stays is told to the one after it.
    #[tokio::test(start_paused = true)]
    async fn the_next_service_removes_what_is_left() {
        let folder = tempfile::tempdir().unwrap();
        let home = Home::open(&folder.path().canonicalize().unwrap()).unwrap();
        let file = || home.read_json::<Vec<String>>(FILE);
        let names = |text: &str| text.chars().map(String::from).collect::<Vec<_>>();
        let calls = AtomicU32::new(0);
        let call = || calls.fetch_add(1, Ordering::SeqCst);

        let first = Containers::open(home.clone());
        assert!(!first.has_left());
        // Docker starts later than the service. A run needs it.
        let started = tokio::time::Instant::now();
        let late = first.remove_left(|left| {
            let answers = call() == 1;
            async move { (answers, left) }
        });
        assert!(late.await);
        assert_eq!(started.elapsed(), PAUSE);
        first.keep(names("ab")).unwrap();

        // It was killed. The next one has a container of its own before Docker
        // answers for the others.
        let second = Containers::open(home.clone());
        second.keep(names("c")).unwrap();
        assert_eq!(file(), names("abc"));
        calls.store(0, Ordering::SeqCst);
        let started = tokio::time::Instant::now();
        let gone = second.remove_left(|left| {
            let first = call() == 0;
            async move { (true, left.into_iter().filter(|name| first && name == "b").collect()) }
        });
        assert!(gone.await);
        assert_eq!((started.elapsed(), file()), (PAUSE, names("c")));

        let third = Containers::open(home.clone());
        calls.store(0, Ordering::SeqCst);
        let started = tokio::time::Instant::now();
        let refused = third.remove_left(|left| {
            call();
            async move { (true, left) }
        });
        assert!(!refused.await);
        assert_eq!((calls.load(Ordering::SeqCst), started.elapsed().as_secs()), (TRIES, 118));
        assert_eq!(file(), names("c"));
    }
}
