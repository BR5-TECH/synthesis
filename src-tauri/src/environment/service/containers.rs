//! The agent containers of the service, in a file (RNV-FR-STRT). A service that
//! ends with no time to remove them leaves them to the next one.

use std::sync::Mutex;
use std::time::Duration;

use super::home::Home;
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};
use crate::runtime::AppHandle;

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

    fn change(&self, change: impl FnOnce(&mut Names)) {
        let mut names = super::lock(&self.names);
        change(&mut names);
        let all: Vec<&String> = names.left.iter().chain(&names.live).collect();
        // A disk with no room is no reason to refuse a turn.
        let _ = self.home.write_json(FILE, &all);
    }

    /// The containers that this service has now.
    pub fn keep(&self, live: Vec<String>) {
        self.change(|names| names.live = live);
    }

    /// Remove what an earlier service left. The answer is whether all of it is
    /// gone. It waits for Docker only where there is something to remove.
    pub async fn remove_left(&self, app: &AppHandle) -> bool {
        let mut left = super::lock(&self.names).left.clone();
        if left.is_empty() {
            return true;
        }
        let found = left.len();
        for again in 0..TRIES {
            if again > 0 {
                tokio::time::sleep(PAUSE).await;
            }
            left = crate::tools::agent_exec::live_containers::remove_by_name(app, left).await;
            if left.is_empty() {
                break;
            }
        }
        self.change(|names| names.left.clone_from(&left));
        logging::log_info(
            app,
            &BUFFER,
            &[Domain::Backend],
            "the agent containers of an earlier service were removed",
            log_fields! { "found" => found as i64, "left" => left.len() as i64 },
        );
        left.is_empty()
    }
}
