//! What the journeys of an author share.
// Each test program uses a part of it.
#![allow(dead_code)]

pub mod folder_host;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use synthesis_lib::environment::laptop::reach::Machines;
use synthesis_lib::environment::laptop::rehearsal::{invoke, laptop, open_window, App, Listener};
use synthesis_lib::runtime::AppHandle;
use synthesis_lib::secret_vault::VaultBackend;

/// Only a failure waits for it.
pub const LIMIT: Duration = Duration::from_secs(90);

/// The keychain of the laptop.
#[derive(Default)]
pub struct Keychain(Mutex<Option<String>>);

impl VaultBackend for Keychain {
    fn read(&self) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn write(&self, value: &str) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(value.to_string());
        Ok(())
    }
    fn delete(&self) -> Result<(), String> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
    fn read_legacy(&self, _: &str, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn delete_legacy(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
}

/// The application of the author, with no window on a screen.
pub struct Laptop {
    pub app: AppHandle,
    events: Arc<Mutex<Vec<(String, Value)>>>,
    /// The application lives as long as its laptop.
    _whole: App,
}

const EVENTS: [&str; 6] = [
    "environment-changed",
    "project-continued",
    "project-resynced",
    "project-tree-changed",
    "graduation-queue-changed",
    "project-move-changed",
];

impl Laptop {
    /// A laptop with its files in `home` and two windows, `main` and `other`.
    pub fn new(home: &Path, machines: Box<dyn Machines>) -> Self {
        let whole = laptop(home, Box::new(Keychain::default()), machines, Box::new(|_, _, _| {}));
        let events: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
        for name in EVENTS {
            let events = events.clone();
            whole.listen_any(name, move |event| {
                let payload = serde_json::from_str(event.payload()).unwrap_or(Value::Null);
                events.lock().unwrap().push((name.to_string(), payload));
            });
        }
        open_window(whole.handle(), "main");
        open_window(whole.handle(), "other");
        Self { app: whole.handle().clone(), events, _whole: whole }
    }

    pub async fn ask(&self, window: &str, cmd: &str, args: Value) -> Value {
        match invoke(&self.app, window, cmd, args).await {
            Ok(answer) => answer,
            Err(error) => panic!("{cmd}: {error}"),
        }
    }

    pub async fn state(&self) -> Value {
        self.ask("other", "list_environments", json!({})).await[0].take()
    }

    pub async fn until_state(&self, state: &str, transport: Value) {
        let ends = tokio::time::Instant::now() + LIMIT;
        loop {
            let now = self.state().await;
            if now["state"] == json!(state) && now["transport"] == transport {
                return;
            }
            assert!(tokio::time::Instant::now() < ends, "no {state} {transport}: {now}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Act on the first event that `accepts` takes, before what sends it goes on.
    pub fn on_first(
        &self,
        name: &'static str,
        accepts: impl Fn(&Value) -> bool + Send + 'static,
        act: impl FnOnce() + Send + 'static,
    ) {
        let act = Mutex::new(Some(act));
        self.app.listen_any(name, move |event| {
            let payload = serde_json::from_str(event.payload()).unwrap_or(Value::Null);
            if accepts(&payload) {
                if let Some(act) = act.lock().unwrap().take() {
                    act();
                }
            }
        });
    }

    /// How many events since [`Self::forget_events`] `accepts` takes.
    pub fn heard(&self, name: &str, accepts: impl Fn(&Value) -> bool) -> usize {
        self.events.lock().unwrap().iter().filter(|(n, p)| n == name && accepts(p)).count()
    }

    /// The next wait is for an event that comes from here on.
    pub fn forget_events(&self) {
        self.events.lock().unwrap().clear();
    }

    pub async fn until_event(&self, name: &str, accepts: impl Fn(&Value) -> bool) {
        let ends = tokio::time::Instant::now() + LIMIT;
        loop {
            let heard = self.events.lock().unwrap().iter().any(|(n, p)| n == name && accepts(p));
            if heard {
                return;
            }
            assert!(tokio::time::Instant::now() < ends, "no event {name}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}
