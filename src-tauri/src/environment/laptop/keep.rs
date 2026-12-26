//! One environment on a laptop: its connection, which comes back by itself, and
//! its state (RNC-FR-STAT … RNC-FR-SYNC).

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::{watch, Notify};

use super::install::{self, Step, Wish};
use super::reach::{self, Failure, Opened, Transport};
use super::record::{DirectAddress, Endpoint};
use super::{cloud, keys, Environments};
use crate::environment::build::{build_time, fit, Fit, BUILD_ID};
use crate::environment::link::{greet, Link};
use crate::environment::protocol::{Host, Laptop, Message};

/// RNC-FR-RETR.
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(30);
/// CLH-FR-ZPXJ: the vendor has no capacity for the VM now.
const CAPACITY_WAIT: Duration = Duration::from_secs(60);
/// A try of this age that did not come to its end can hang on a path that is
/// gone, so a new sign starts another one. Each one that a sign replaced gives
/// the next one more time, so many signs do not stop a slow connection.
const OLD_TRY: Duration = Duration::from_secs(5);
const LONGEST_TRY: Duration = Duration::from_secs(80);
/// A try that waits for the author (CPV-FR-CLDC) is over at this age.
const OLD_APPROVAL: Duration = Duration::from_secs(6 * 60);
/// RNC-FR-WAYS: how long SSH waits for the direct connection. It waits longer where
/// the last connection was direct, because the laptop probably did not move.
const DIRECT_AHEAD: Duration = Duration::from_millis(300);
const DIRECT_AGAIN_AHEAD: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Reconnecting,
    Failed,
}

/// RNC-FR-STAT: what the author sees of a connection.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: State,
    pub step: Option<Step>,
    pub transport: Option<Transport>,
    /// The host or the address of the connection that stands.
    pub address: Option<String>,
    /// CPV-FR-CLDC: where the author approves the connection that is made.
    pub approval: Option<String>,
    /// Why the last try failed, also while the next one is on its way.
    pub failure: Option<Failure>,
    /// The time of the next try, in Unix milliseconds.
    pub next_try_ms: Option<u64>,
    pub host: Option<Host>,
}

/// The wait after `failed` tries that failed one after the other.
pub fn wait_after(failed: u32) -> Duration {
    (FIRST_WAIT * 2u32.saturating_pow(failed.saturating_sub(1).min(10))).min(LONGEST_WAIT)
}

/// The wait after a failure with `code`.
fn wait_for(code: &str, failed: u32) -> Duration {
    match code {
        install::ERR_UPDATE_WAITS => LONGEST_WAIT,
        crate::compute::ERR_CAPACITY => CAPACITY_WAIT,
        _ => wait_after(failed),
    }
}

/// The key pair and the name of this laptop.
pub fn this_laptop() -> Result<(crate::environment::tls::Identity, Laptop), Failure> {
    let identity =
        keys::identity().map_err(|message| Failure::new("environment_failed", message, true))?;
    let name = crate::environment::computer_name();
    let laptop = Laptop { id: identity.id(), name };
    Ok((identity, laptop))
}

/// The service first asks the server of the sign-in for its address.
const SIGN_IN_WAIT: Duration = Duration::from_secs(120);

pub struct Environment {
    pub id: String,
    pub link: Link,
    status: watch::Sender<Status>,
    /// The author or a window wants this connection.
    wanted: AtomicBool,
    runs: Mutex<bool>,
    /// Ends the wait before the next try.
    wake: Notify,
    update_now: AtomicBool,
    /// The windows had a connection, so the next one is a return (RNC-FR-SYNC).
    was_connected: AtomicBool,
    /// When the last connection ended.
    lost_at: Mutex<Option<std::time::Instant>>,
    /// The way of the last connection.
    last_way: Mutex<Option<Transport>>,
    /// The system keychain refused the key of the secrets (RNV-FR-LCKD).
    pub key_not_kept: AtomicBool,
    /// When the author last started a sign-in in the browser.
    sign_in: Mutex<Option<std::time::Instant>>,
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Environment {
    pub fn new(id: &str) -> Arc<Self> {
        Arc::new(Self {
            id: id.to_string(),
            link: Link::default(),
            status: watch::Sender::new(Status::default()),
            wanted: Default::default(),
            runs: Default::default(),
            wake: Notify::new(),
            update_now: Default::default(),
            was_connected: Default::default(),
            lost_at: Default::default(),
            last_way: Default::default(),
            key_not_kept: Default::default(),
            sign_in: Default::default(),
        })
    }

    pub fn expect_sign_in(&self) {
        *lock(&self.sign_in) = Some(std::time::Instant::now());
    }

    /// Whether the author waits for the address of a sign-in. One start gives one.
    pub fn take_sign_in(&self) -> bool {
        lock(&self.sign_in).take().is_some_and(|started| started.elapsed() < SIGN_IN_WAIT)
    }

    pub fn status(&self) -> Status {
        self.status.borrow().clone()
    }

    pub fn set_locked(&self, locked: bool) {
        self.status.send_if_modified(|status| match &mut status.host {
            Some(host) if host.locked != locked => {
                host.locked = locked;
                true
            }
            _ => false,
        });
    }

    fn change(&self, all: &Environments, change: impl FnOnce(&mut Status)) {
        let changed = self.status.send_if_modified(|status| {
            let before = status.clone();
            change(status);
            *status != before
        });
        if changed {
            all.publish(&self.id);
        }
    }

    /// Connect, or try again at once.
    pub fn want(self: &Arc<Self>, all: &Arc<Environments>) {
        let starts = {
            let mut runs = lock(&self.runs);
            self.wanted.store(true, Ordering::SeqCst);
            !std::mem::replace(&mut *runs, true)
        };
        // Who waits for the result must not read the one of an earlier try.
        self.change(all, |status| {
            if matches!(status.state, State::Failed | State::Disconnected) {
                let host = status.host.take();
                *status = Status { state: State::Connecting, host, ..Default::default() };
            }
        });
        if !starts {
            self.wake.notify_one();
            return;
        }
        tauri::async_runtime::spawn({
            let (own, all) = (self.clone(), all.clone());
            async move { own.keep(&all).await }
        });
    }

    /// CPV-FR-CLDC: the host asks for an approval outside the connection that is
    /// kept, or the wait for it ended.
    pub fn show_approval(&self, all: &Environments, address: Option<&str>) {
        self.change(all, |status| status.approval = address.map(str::to_string));
    }

    /// RNC-FR-UPDT: replace the service and do not wait for its work.
    pub fn update_now(self: &Arc<Self>, all: &Arc<Environments>) {
        self.update_now.store(true, Ordering::SeqCst);
        self.want(all);
    }

    /// A sign that the network can be another one now: look at the connection
    /// that stands, or try at once.
    pub fn look(&self) {
        self.link.check();
        if self.wanted.load(Ordering::SeqCst) && !self.link.is_up() {
            self.wake.notify_one();
        }
    }

    pub fn leave(&self, all: &Environments) {
        self.wanted.store(false, Ordering::SeqCst);
        self.link.hang_up();
        self.wake.notify_one();
        self.change(all, |status| *status = Status::default());
    }

    /// Wait until the environment is connected, or until it is clear that it
    /// will not be.
    pub async fn ready(&self) -> Result<(), Failure> {
        let mut status = self.status.subscribe();
        let settled = status
            .wait_for(|s| matches!(s.state, State::Connected | State::Failed | State::Disconnected))
            .await
            .map(|status| status.clone())
            .unwrap_or_default();
        match settled.state {
            State::Connected => Ok(()),
            _ => Err(settled.failure.unwrap_or_else(|| {
                Failure::new("environment_disconnected", "The connection was ended.", true)
            })),
        }
    }

    /// Ask the service something for the application itself.
    pub async fn ask(&self, cmd: &str, args: Value) -> Result<Value, String> {
        self.ask_for("connection", cmd, args).await
    }

    pub async fn ask_for(&self, window: &str, cmd: &str, args: Value) -> Result<Value, String> {
        let body = args.to_string().into_bytes();
        let reply = self
            .link
            .request(window, cmd, Vec::new(), false, body)
            .await
            .map_err(|error| error.wire())?;
        let value: Value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
        match reply.ok {
            true => Ok(value),
            false => Err(value.as_str().map_or(value.to_string(), str::to_string)),
        }
    }

    /// Whether the loop ends. The answer and the end are one step, so a `want`
    /// at the same time starts a new loop.
    fn ends(&self) -> bool {
        let mut runs = lock(&self.runs);
        let ends = !self.wanted.load(Ordering::SeqCst);
        if ends {
            *runs = false;
        }
        ends
    }

    async fn keep(self: Arc<Self>, all: &Arc<Environments>) {
        let mut failed = 0;
        let mut patience = OLD_TRY;
        while !self.ends() {
            let was_connected = self.was_connected.load(Ordering::SeqCst);
            self.change(all, |status| {
                if !self.wanted.load(Ordering::SeqCst) {
                    return;
                }
                status.state = if was_connected { State::Reconnecting } else { State::Connecting };
                status.transport = None;
                status.address = None;
                status.approval = None;
                status.next_try_ms = None;
                status.step = Some(Step::Connect);
            });
            let tried = tokio::select! {
                tried = self.open(all) => tried,
                () = self.given_up(patience, all.now_ms(), || all.now_ms()) => {
                    patience = (patience * 2).min(LONGEST_TRY);
                    continue;
                }
            };
            patience = OLD_TRY;
            let failure = match tried {
                Ok(opened) => {
                    failed = 0;
                    self.was_connected.store(true, Ordering::SeqCst);
                    self.serve(all, opened, was_connected).await;
                    if !all.shows(&self.id) {
                        self.was_connected.store(false, Ordering::SeqCst);
                        // RNC-FR-RETR: no window waits for it.
                        self.wanted.store(false, Ordering::SeqCst);
                        self.change(all, |status| *status = Status::default());
                    }
                    continue;
                }
                Err(failure) => failure,
            };
            failed += 1;
            all.log("an environment could not be reached", &self.id, None, &failure.code);
            // The wait for the work of an older service is a wait like that for
            // the network.
            let waits = failure.code == install::ERR_UPDATE_WAITS;
            if failure.fatal || !(waits || all.shows(&self.id)) {
                // A window that shows the environment can ask again.
                self.wanted.store(false, Ordering::SeqCst);
                self.change(all, |status| {
                    *status = Status {
                        state: State::Failed,
                        failure: Some(failure),
                        host: status.host.take(),
                        ..Default::default()
                    };
                });
                continue;
            }
            let wait = wait_for(&failure.code, failed);
            let next = all.now_ms() + wait.as_millis() as u64;
            self.change(all, |status| {
                status.failure = Some(failure);
                status.step = None;
                status.approval = None;
                status.next_try_ms = Some(next);
            });
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                () = self.wake.notified() => {}
            }
        }
    }

    /// The author ended the connection while it is made, or a sign came that
    /// calls for a new try (RNC-FR-RETR, RNC-FR-SKSW). The clock is that of the wall, so the
    /// time of a sleep counts. The transfer of the service program and an approval
    /// take their time, and SSH itself finds a path that is gone under them. The
    /// way back from the browser is such a sign too.
    async fn given_up(&self, patience: Duration, began_ms: u64, now_ms: impl Fn() -> u64) {
        while self.wanted.load(Ordering::SeqCst) {
            self.wake.notified().await;
            // The wait for an approval counts no sleep, and the address is dead then.
            let limit = match self.status.borrow().step {
                Some(Step::Install | Step::StartMachine) => continue,
                Some(Step::Approve) => patience.max(OLD_APPROVAL),
                _ => patience,
            };
            if now_ms().saturating_sub(began_ms) >= limit.as_millis() as u64 {
                return;
            }
        }
    }

    /// Open one connection on the ways of the record (RNC-FR-WAYS).
    async fn open(&self, all: &Arc<Environments>) -> Result<Opened, Failure> {
        let app = all.app();
        let record = all.record(&self.id)?;
        let (identity, laptop) = this_laptop()?;
        let last = *lock(&self.last_way);
        let (direct, ssh) = record.ways();
        let Some(host) = ssh else {
            let Some(address) = direct else {
                return Err(Failure::new(
                    "environment_failed",
                    "This environment has no connection. Add one in its settings.",
                    true,
                ));
            };
            return self.open_direct(&address, &identity, &laptop, false).await;
        };
        let asks = |address: Option<&str>| {
            if address.is_some() {
                all.log("an environment asks for an approval", &self.id, None, "asks");
            }
            self.change(all, |status| {
                // The author can leave while the host asks.
                if !self.wanted.load(Ordering::SeqCst) {
                    return;
                }
                status.step = Some(if address.is_some() { Step::Approve } else { Step::Connect });
                status.approval = address.map(str::to_string);
            });
        };
        let step = |step| {
            self.change(all, |status| {
                if self.wanted.load(Ordering::SeqCst) {
                    status.step = Some(step);
                }
            })
        };
        // CLH-FR-RSKV: a VM that is off answers on no way.
        let doubt = cloud::awake(all, host, &step).await?;
        let because = |failure| cloud::reason(doubt.clone(), failure);
        let machine = match direct {
            None => all.machines().open(&app, host, &asks).await.map_err(because)?,
            Some(address) => {
                let direct = self.open_direct(&address, &identity, &laptop, true);
                let ssh = all.machines().open(&app, host, &asks);
                match first_ready(direct, ssh, ahead_of_ssh(last)).await.map_err(because)? {
                    First::Direct(opened) => return Ok(opened),
                    First::Ssh(machine) => machine,
                }
            }
        };
        let update_now = self.update_now.load(Ordering::SeqCst);
        let known = last == Some(Transport::Ssh);
        if known {
            // A try that fails asks the host again.
            *lock(&self.last_way) = None;
        }
        let comes_back = self.link.comes_back();
        let wish = Wish { laptop: &laptop, comes_back, update_now, known, step: &step };
        let opened = install::open(&app, machine, &wish).await?;
        self.update_now.store(false, Ordering::SeqCst);
        if opened.greeted.host.environment != self.id {
            return Err(Failure::new(
                reach::ERR_IDENTITY,
                "This host has another environment than before. Remove the environment here and add it again.",
                true,
            ));
        }
        Ok(opened)
    }

    async fn open_direct(
        &self,
        addresses: &[Endpoint],
        identity: &crate::environment::tls::Identity,
        laptop: &Laptop,
        first: bool,
    ) -> Result<Opened, Failure> {
        let (reader, writer, address) = reach::direct(addresses, &self.id, identity, first).await?;
        let greeted = greet(reader, writer, laptop, None, self.link.comes_back()).await?;
        let theirs = (greeted.host.build.as_str(), greeted.host.build_time);
        match fit((BUILD_ID, build_time()), theirs) {
            Fit::Same => {
                Ok(Opened { greeted, transport: Transport::Direct, address, machine: None })
            }
            Fit::LaptopTooOld => Err(install::too_old(&greeted.host)),
            Fit::Replace => Err(Failure::new(
                install::ERR_SERVICE_TOO_OLD,
                "The service is older than this application. Unpack the package of this version on the host and run `./synthesis-host install` in it, or add an SSH connection.",
                true,
            )),
        }
    }

    /// Serve a connection to its end.
    async fn serve(self: &Arc<Self>, all: &Arc<Environments>, opened: Opened, again: bool) {
        let Opened { greeted, transport, address, machine } = opened;
        *lock(&self.last_way) = Some(transport);
        let continues = greeted.continues();
        let away = lock(&self.lost_at).take().map(|at| at.elapsed());
        let mut host = greeted.host.clone();
        if host.locked {
            // RNV-FR-LCKD. The message goes out before each request.
            if let Some(key) = keys::vault_key(&self.id) {
                greeted.outbox.send(Message::Unlock { key }, Vec::new());
                host.locked = false;
            }
        }
        let sink = super::sink::Receiver { all: all.clone(), environment: self.clone() };
        let arrive = async {
            self.link.come_up().await;
            if !self.wanted.load(Ordering::SeqCst) {
                self.link.hang_up();
            }
            // RNC-FR-HMQE: the service sends what the windows missed, so nobody
            // waits for more.
            if !continues {
                if let Some(locked) = self.learn(all, &host).await {
                    host.locked = locked;
                }
            }
            self.change(all, |status| {
                *status = Status {
                    state: State::Connected,
                    transport: Some(transport),
                    address: Some(address.clone()).filter(|address| !address.is_empty()),
                    host: Some(host.clone()),
                    ..Default::default()
                }
            });
            if !continues {
                all.come_back(self).await;
            }
            all.log("an environment is connected", &self.id, Some(transport), "ok");
            if again {
                let how = if continues { "continued" } else { "resynced" };
                all.log_return(&self.id, how, away.unwrap_or_default());
                all.came_back(
                    &self.id,
                    if continues { super::PROJECT_CONTINUED } else { super::PROJECT_RESYNCED },
                );
            }
            if continues {
                if let Some(locked) = self.learn(all, &host).await {
                    self.set_locked(locked);
                    all.publish(&self.id);
                }
            }
            // RNC-FR-DWPX.
            let mut slow = self.link.slow();
            while slow.changed().await.is_ok() {
                all.publish(&self.id);
            }
        };
        let ended = tokio::select! {
            ended = self.link.serve(greeted, &sink) => Some(ended),
            () = arrive => None,
        };
        drop(machine);
        *lock(&self.lost_at) = Some(std::time::Instant::now());
        if let Some(ended) = ended {
            all.log_end(&self.id, transport, &ended);
        }
    }

    /// The author changed something of the environment.
    pub async fn look_again(&self, all: &Environments) {
        let Some(host) = self.status().host else { return };
        if let Some(locked) = self.learn(all, &host).await {
            self.set_locked(locked);
        }
        all.publish(&self.id);
    }

    /// Bring to the record what the service says of itself. The answer is whether
    /// its secrets are locked.
    async fn learn(&self, all: &Environments, host: &Host) -> Option<bool> {
        let status = self.ask("environment_status", json!({})).await.ok()?;
        let is_open = status["paired"] == json!(true) && status["direct"]["enabled"] == json!(true);
        let now = is_open
            .then(|| DirectAddress::told(&status["direct"]["port"], &status["addresses"]))
            .flatten();
        all.change_record(&self.id, |record| {
            record.os = host.os.clone();
            record.direct = DirectAddress::learned(is_open, now, record.direct.take());
        });
        Some(status["locked"] == json!(true))
    }
}

fn ahead_of_ssh(last: Option<Transport>) -> Duration {
    match last {
        Some(Transport::Direct) => DIRECT_AGAIN_AHEAD,
        _ => DIRECT_AHEAD,
    }
}

enum First<D, S> {
    Direct(D),
    Ssh(S),
}

/// RNC-FR-WAYS: the way that is ready first. SSH starts later, or when the direct
/// connection fails. A service with another identity ends both (RNC-FR-TLSM).
async fn first_ready<D, S>(
    direct: impl Future<Output = Result<D, Failure>>,
    ssh: impl Future<Output = Result<S, Failure>>,
    ahead: Duration,
) -> Result<First<D, S>, Failure> {
    let failed = Notify::new();
    let ssh = async {
        tokio::select! {
            () = tokio::time::sleep(ahead) => {}
            () = failed.notified() => {}
        }
        ssh.await
    };
    tokio::pin!(direct, ssh);
    tokio::select! {
        biased;
        opened = &mut direct => match opened {
            Ok(opened) => Ok(First::Direct(opened)),
            Err(failure) if failure.code == reach::ERR_IDENTITY => Err(failure),
            Err(_) => {
                failed.notify_one();
                ssh.await.map(First::Ssh)
            }
        },
        machine = &mut ssh => match machine {
            Ok(machine) => Ok(First::Ssh(machine)),
            // What SSH says is what the author can correct.
            Err(failure) => match direct.await {
                Ok(opened) => Ok(First::Direct(opened)),
                Err(other) if other.code == reach::ERR_IDENTITY => Err(other),
                Err(_) => Err(failure),
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNC-FR-WAYS, RNC-FR-TLSM: the way that is ready first, with some time ahead
    // for the direct one. Times are in milliseconds.
    #[tokio::test(start_paused = true)]
    async fn the_way_that_is_ready_first_is_used() {
        const GONE: &str = "environment_unreachable";
        let ahead = [None, Some(Transport::Ssh), Some(Transport::Direct)].map(ahead_of_ssh);
        assert_eq!(ahead.map(|ahead| ahead.as_millis()), [300, 300, 3_000]);
        let after = |ms, result: Result<&'static str, &'static str>| async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            result.map_err(|code| Failure::new(code, "", false))
        };
        for (name, direct, ssh, ahead, expected, took) in [
            ("on the LAN", (5, Ok("d")), (80, Ok("s")), 300, Ok("d"), 5),
            ("away", (3_000, Err(GONE)), (900, Ok("s")), 300, Ok("s"), 1_200),
            ("refused at once", (10, Err(GONE)), (900, Ok("s")), 3_000, Ok("s"), 910),
            ("a slow direct one", (700, Ok("d")), (900, Ok("s")), 300, Ok("d"), 700),
            ("no SSH", (2_000, Ok("d")), (100, Err("ssh")), 300, Ok("d"), 2_000),
            (
                "another one late",
                (2_000, Err(reach::ERR_IDENTITY)),
                (100, Err("ssh")),
                300,
                Err(reach::ERR_IDENTITY),
                2_000,
            ),
            ("nothing", (3_000, Err(GONE)), (100, Err("ssh")), 300, Err("ssh"), 3_000),
            (
                "another one",
                (50, Err(reach::ERR_IDENTITY)),
                (900, Ok("s")),
                300,
                Err(reach::ERR_IDENTITY),
                50,
            ),
        ] {
            let began = tokio::time::Instant::now();
            let direct = after(direct.0, direct.1);
            let first =
                first_ready(direct, after(ssh.0, ssh.1), Duration::from_millis(ahead)).await;
            let first = first.map(|(First::Direct(way) | First::Ssh(way))| way);
            assert_eq!(
                first.as_ref().map_err(|f| f.code.as_str()),
                expected.as_ref().copied().as_ref().map_err(|e| **e),
                "{name}"
            );
            assert_eq!(began.elapsed().as_millis(), took, "{name}");
        }
    }

    // RNC-FR-RETR, CLH-FR-ZPXJ: from 1 to 30 seconds, and it stays there. A vendor
    // with no capacity is asked each minute.
    #[test]
    fn the_wait_grows_to_thirty_seconds() {
        let waits: Vec<u64> = [1, 2, 3, 5, 6, 7, 4000].map(|n| wait_after(n).as_secs()).to_vec();
        assert_eq!(waits, [1, 2, 4, 16, 30, 30, 30]);
        assert_eq!(wait_for(crate::compute::ERR_CAPACITY, 1).as_secs(), 60);
        assert_eq!(wait_for(crate::compute::ERR_SSH_UNREACHABLE, 3).as_secs(), 4);
    }

    // RNC-FR-RETR, RNC-FR-SKSW: a sign that comes in a try of some age starts a new
    // one. A young try goes on, and so do the transfer of the service program and
    // the start of a VM.
    #[tokio::test(start_paused = true)]
    async fn a_sign_replaces_a_try_that_can_hang() {
        for (patience, age_ms, step, replaced) in [
            (OLD_TRY, 4_000, Step::Start, false),
            (OLD_TRY, 5_000, Step::Start, true),
            (OLD_TRY, 5_000, Step::Connect, true),
            (OLD_TRY * 2, 9_000, Step::Start, false),
            (OLD_TRY * 2, 10_000, Step::Start, true),
            (OLD_TRY, 60_000, Step::Install, false),
            (OLD_TRY, 60_000, Step::StartMachine, false),
            (OLD_TRY, 300_000, Step::Approve, false),
            (OLD_TRY, 360_000, Step::Approve, true),
        ] {
            let environment = Environment::new("one");
            environment.wanted.store(true, Ordering::SeqCst);
            environment.status.send_modify(|status| status.step = Some(step));
            environment.look();
            let given_up = environment.given_up(patience, 0, || age_ms);
            let ended = tokio::time::timeout(Duration::from_secs(1), given_up).await.is_ok();
            assert_eq!(ended, replaced, "{step:?} after {age_ms} ms of {patience:?}");
        }
    }
}
