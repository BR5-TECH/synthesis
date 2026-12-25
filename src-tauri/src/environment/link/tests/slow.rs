//! A laptop and a service on a slow network that breaks (`RNC-remote-connection.md`,
//! "Slow networks"). The service has the sessions of the real one, and a test says
//! what each command answers.

use std::sync::{Arc, Mutex};

use super::network::{Network, Path, FOUR_G, WEAK_CELLULAR};
use super::*;
use crate::environment::host::sessions::{accept, finish, Asker, Session, Sessions};

const MB: usize = 1_000_000;

type Command = Box<dyn Fn(&str, &[u8]) -> Vec<u8> + Send + Sync>;

struct Service {
    identity: Identity,
    sessions: Mutex<Sessions>,
    began: Instant,
    /// The commands that ran, in their order.
    ran: Mutex<Vec<(String, Vec<u8>)>>,
    command: Command,
}

impl Service {
    fn new(command: Command) -> Arc<Self> {
        Arc::new(Self {
            identity: Identity::generate().unwrap(),
            sessions: Mutex::default(),
            began: Instant::now(),
            ran: Mutex::default(),
            command,
        })
    }

    fn now(&self) -> u64 {
        self.began.elapsed().as_millis() as u64
    }

    fn event(&self, name: &str, payload: &str) {
        self.sessions.lock().unwrap().event(name, None, payload, self.now());
    }

    fn request(&self, session: u64, message: Message, body: Vec<u8>) {
        let Message::Request { id, window, cmd, has, base, .. } = message else { return };
        let request = (id.as_str(), window.as_str(), &base);
        let document = carries_document(&cmd);
        let Some(body) = accept(&self.sessions, session, request, body, document) else { return };
        let answer = (self.command)(&cmd, &body);
        if cmd == "write_terminal_input" {
            self.sessions.lock().unwrap().channel("l1", &window, 7, true, &body);
        }
        self.ran.lock().unwrap().push((cmd, body));
        let caller = self.sessions.lock().unwrap().caller_of(session);
        let asker = Asker { laptop: "l1".to_string(), caller, id, has };
        finish(&self.sessions, self.now(), &asker, (true, false, answer));
    }

    /// What `service/session.rs` does with a connection.
    async fn serve(self: Arc<Self>, (reader, writer): super::network::Side) {
        let outbox = Outbox::default();
        let writes = outbox.clone();
        tokio::spawn(async move {
            let _ = writes.write_to(writer).await;
            writes.close();
        });
        let mut inbox = Inbox::new(reader, outbox.clone());
        let Ok((Message::Hello { laptop, nonce, comes_back, .. }, _)) = inbox.receive().await
        else {
            return;
        };
        let proof = self.identity.prove(&nonce, &laptop.id).unwrap();
        let mut host = super::host(&self.identity, "run");
        host.build = BUILD_ID.to_string();
        inbox.trust();
        let session = Session::new(laptop, outbox.clone(), inbox.partials());
        let joined =
            self.sessions.lock().unwrap().join(session, &comes_back, self.now(), |back| {
                Message::Welcome { host, proof, back }
            });
        let session = joined.session;
        let mut sign = interval(SIGN_OF_LIFE);
        let (sender, mut received) = tokio::sync::mpsc::channel::<Parcel>(64);
        tokio::spawn(async move {
            while let Ok(parcel) = inbox.receive().await {
                if sender.send(parcel).await.is_err() {
                    break;
                }
            }
        });
        loop {
            tokio::select! {
                parcel = received.recv() => {
                    let Some((message, body)) = parcel else { break };
                    match message {
                        Message::Ping { number, heard } => {
                            self.sessions.lock().unwrap().heard(session, heard);
                            outbox.send(Message::Pong { number, waits: false }, Vec::new());
                        }
                        Message::Request { .. } => self.request(session, message, body),
                        Message::Rest { id, from } => {
                            let whole =
                                self.sessions.lock().unwrap().rest(session, &id, from, body);
                            if let Some((message, body)) = whole {
                                self.request(session, message, body);
                            }
                        }
                        Message::Again { id, from, .. } => {
                            self.sessions.lock().unwrap().again("l1", &id, from);
                        }
                        Message::Confirm { ids } => {
                            self.sessions.lock().unwrap().confirm("l1", &ids);
                        }
                        _ => {}
                    }
                }
                _ = sign.tick() => {
                    if outbox.heard_at().elapsed() > SILENT_LIMIT
                        || !outbox.send(Message::ping(), Vec::new())
                    {
                        break;
                    }
                }
            }
        }
        self.sessions.lock().unwrap().leave(session, self.now());
    }
}

/// What the windows of the laptop got.
#[derive(Default)]
struct Window {
    events: Mutex<Vec<String>>,
    output: Mutex<Vec<u8>>,
    resyncs: AtomicU64,
}

impl Sink for Window {
    fn event(&self, _: &str, _: Option<&str>, body: Vec<u8>) {
        self.events.lock().unwrap().push(String::from_utf8(body).unwrap());
    }
    fn channel(&self, _: &str, _: u32, _: bool, body: Vec<u8>) {
        self.output.lock().unwrap().extend(body);
    }
    fn resync(&self) {
        self.resyncs.fetch_add(1, Ordering::SeqCst);
    }
    fn taken(&self, _: &str, _: &str) {}
    fn vault_key(&self, _: &str) {}
    fn port_data(&self, _: u64, _: Vec<u8>) {}
    fn port_closed(&self, _: u64) {}
}

struct Ends {
    continued: bool,
    ended: Ended,
}

struct Laptop {
    link: Arc<Link>,
    window: Arc<Window>,
    service: Arc<Service>,
}

impl Laptop {
    fn new(service: &Arc<Service>) -> Self {
        Self { link: Arc::default(), window: Arc::default(), service: service.clone() }
    }

    /// One connection. The path is there as long as the answer.
    async fn connect(&self, network: Network) -> (Path, tokio::task::JoinHandle<Ends>) {
        let ((reader, writer), far, path) = network.path();
        tokio::spawn(self.service.clone().serve(far));
        let own = super::laptop();
        let greeted = greet(reader, writer, &own, None, self.link.comes_back()).await.unwrap();
        let (link, window) = (self.link.clone(), self.window.clone());
        let continued = greeted.continues();
        let serves = tokio::spawn(async move {
            let ended = link.serve(greeted, window.as_ref()).await;
            Ends { continued, ended }
        });
        self.link.come_up().await;
        (path, serves)
    }

    /// Stay connected, with a break of the link after each `stands`. Gives the
    /// bytes that went out and that came.
    async fn stay(&self, network: Network, stands: Duration, until: impl Fn() -> bool) -> [u64; 2] {
        let mut bytes = [0; 2];
        loop {
            let (path, serves) = self.connect(network).await;
            let end = Instant::now() + stands;
            while Instant::now() < end && !until() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            drop(path);
            let traffic = serves.await.unwrap().ended.traffic;
            bytes[0] += traffic.sent_packed;
            bytes[1] += traffic.received_packed;
            if until() {
                return bytes;
            }
        }
    }

    fn ask(&self, cmd: &str, body: Vec<u8>) -> tokio::task::JoinHandle<Result<Reply, LinkError>> {
        let waiting = self.link.begin("w", cmd, Vec::new(), false, body);
        let link = self.link.clone();
        tokio::spawn(async move { link.wait(waiting).await })
    }
}

/// Text that does not get smaller by much.
fn noise(size: usize) -> Vec<u8> {
    let mut state = 7u64;
    let mut byte = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"[(state >> 58) as usize]
    };
    (0..size).map(|_| byte()).collect()
}

fn image(size: usize) -> Vec<u8> {
    let mut body = br#"{"terminalId":"t","data":""#.to_vec();
    body.extend(noise(size));
    body.extend(br#""}"#);
    body
}

// RNC-FR-DEAD, RNC-FR-ERJA: a transfer that takes minutes comes to its end, on one
// connection and on many, in both directions.
#[tokio::test(start_paused = true)]
async fn a_large_transfer_comes_to_its_end() {
    for (name, uploads, breaks, size) in [
        ("an upload", true, false, 10 * MB),
        ("an upload with breaks", true, true, 4 * MB),
        ("an answer with breaks", false, true, 4 * MB),
    ] {
        let answer = noise(size);
        let large = answer.clone();
        let service = Service::new(Box::new(move |cmd, _| match cmd {
            "read" => large.clone(),
            _ => b"1".to_vec(),
        }));
        let laptop = Laptop::new(&service);
        let body = if uploads { image(size) } else { b"{}".to_vec() };
        let cmd = if uploads { "save_terminal_paste_image" } else { "read" };
        let asked = laptop.ask(cmd, body.clone());
        let stands = Duration::from_secs(if breaks { 20 } else { 3600 });
        let bytes = laptop.stay(WEAK_CELLULAR, stands, || asked.is_finished()).await;
        let reply = asked.await.unwrap().unwrap();
        let expected = if uploads { b"1".to_vec() } else { answer.clone() };
        assert!(reply.body == expected, "{name}: the answer is whole");
        let ran = service.ran.lock().unwrap();
        assert!(ran.len() == 1 && ran[0].1 == body, "{name}: it ran one time, with its bytes");
        // Base64 gets smaller by a quarter, and less than 10% goes out two times.
        let bytes = bytes[usize::from(!uploads)];
        let least = size as u64 / 4 * 3;
        assert!((least..least + least / 10).contains(&bytes), "{name}: {bytes} bytes");
    }
}

// RNC-FR-YTRN: the network can get slow under a transfer at any moment, and fast
// again. The transfer goes on, and so do the other messages.
#[tokio::test(start_paused = true)]
async fn a_transfer_goes_on_when_the_network_changes() {
    for after_ms in (100..2_500).step_by(200) {
        let service = Service::new(Box::new(|_, _| b"1".to_vec()));
        let laptop = Laptop::new(&service);
        let (path, _serves) = laptop.connect(FOUR_G).await;
        let upload = laptop.ask("store_draft_image", image(3 * MB));
        tokio::time::sleep(Duration::from_millis(after_ms)).await;
        path.set_rate(WEAK_CELLULAR.rate);
        let limit = Duration::from_secs(60);
        let other = tokio::time::timeout(limit, laptop.ask("list_drafts", b"{}".to_vec())).await;
        assert!(other.is_ok(), "slow after {after_ms} ms: another request waits for ever");
        path.set_rate(FOUR_G.rate);
        let ends = tokio::time::timeout(limit, upload).await;
        assert!(ends.is_ok(), "slow after {after_ms} ms: the upload stopped");
    }
}

// RNC-FR-DEAD: a connection that brings nothing ends, with no other sign. One byte at
// a time is a sign of life.
#[tokio::test(start_paused = true)]
async fn each_byte_is_a_sign_of_life() {
    let service = Service::new(Box::new(|_, _| b"1".to_vec()));
    let laptop = Laptop::new(&service);
    let (path, serves) = laptop.connect(WEAK_CELLULAR).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    path.vanish();
    let gone = Instant::now();
    assert_eq!(serves.await.unwrap().ended.why, "silent");
    assert!((25..=40).contains(&gone.elapsed().as_secs()), "{:?}", gone.elapsed());

    let identity = Identity::generate().unwrap();
    let (near, far) = tokio::io::duplex(1024);
    let (reader, writer) = tokio::io::split(near);
    let (hears, mut says) = tokio::io::split(far);
    let service = async {
        let mut inbox = Inbox::new(hears, Outbox::default());
        let Ok((Message::Hello { nonce, laptop, .. }, _)) = inbox.receive().await else {
            panic!("the laptop speaks first");
        };
        let proof = identity.prove(&nonce, &laptop.id).unwrap();
        let host = super::host(&identity, "run");
        let outbox = Outbox::default();
        outbox.send(Message::Welcome { host, proof, back: Back::default() }, Vec::new());
        outbox.close();
        let mut bytes = Vec::new();
        outbox.write_to(&mut bytes).await.unwrap();
        tokio::io::AsyncWriteExt::write_all(&mut says, &bytes).await.unwrap();
        tokio::spawn(async move { while inbox.receive().await.is_ok() {} });
    };
    let own = super::laptop();
    let greets = greet(reader, writer, &own, None, ComesBack::default());
    let (greeted, ()) = tokio::join!(greets, service);
    let link = Arc::new(Link::default());
    let serving = tokio::spawn({
        let link = link.clone();
        async move { link.serve(greeted.unwrap(), &Deaf).await }
    });
    link.come_up().await;
    // The start of a frame of 200 bytes.
    let head = [&[0u8, 0, 0, 0, 1][..], &200u32.to_be_bytes()].concat();
    tokio::io::AsyncWriteExt::write_all(&mut says, &head).await.unwrap();
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_secs(9)).await;
        tokio::io::AsyncWriteExt::write_all(&mut says, b"x").await.unwrap();
    }
    assert!(!serving.is_finished());
}

// RNC-FR-YTRN, RNC-FR-BQLE: a key press shows its result soon, while a large answer
// and a large request are on their way.
#[tokio::test(start_paused = true)]
async fn a_key_press_does_not_wait_for_a_large_transfer() {
    let service = Service::new(Box::new(|cmd, _| match cmd {
        "read" => noise(10 * MB),
        _ => b"1".to_vec(),
    }));
    let laptop = Laptop::new(&service);
    let (_path, _serves) = laptop.connect(WEAK_CELLULAR).await;
    let transfers =
        [laptop.ask("read", b"{}".to_vec()), laptop.ask("store_draft_image", image(10 * MB))];
    let most = WEAK_CELLULAR.delay * 2 + Duration::from_millis(300);
    for key in 0..40usize {
        tokio::time::sleep(Duration::from_millis(1_700)).await;
        let pressed = Instant::now();
        laptop.ask("write_terminal_input", b"k".to_vec());
        while laptop.window.output.lock().unwrap().len() <= key {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(pressed.elapsed() <= most, "key {key} took {:?}", pressed.elapsed());
    }
    assert!(transfers.iter().all(|transfer| !transfer.is_finished()));
}

// RNC-FR-OZKD, RNC-FR-ONCE: keys and parts of a paste arrive in order and one time,
// also where the link breaks between them.
#[tokio::test(start_paused = true)]
async fn the_keys_keep_their_order() {
    let service = Service::new(Box::new(|_, _| b"null".to_vec()));
    let laptop = Laptop::new(&service);
    let keys: Vec<Vec<u8>> = (0..5_000usize)
        .map(|n| [n.to_string().into_bytes(), noise(if n % 50 == 0 { 20_000 } else { 0 })].concat())
        .collect();
    let types = async {
        for key in &keys {
            laptop.ask("write_terminal_input", key.clone());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let all_ran = || service.ran.lock().unwrap().len() >= keys.len();
    tokio::join!(types, laptop.stay(WEAK_CELLULAR, Duration::from_secs(7), all_ran));
    let ran = service.ran.lock().unwrap();
    assert_eq!(ran.len(), keys.len());
    assert!(ran.iter().zip(&keys).all(|((_, ran), key)| ran == key), "in order");
}

// RNC-FR-HMQE, RNC-FR-SYNC: after a short break the laptop gets the events that it
// missed, one time and in order. After a long one it reads its state again.
#[tokio::test(start_paused = true)]
async fn a_short_break_costs_only_what_was_missed() {
    for (away, continues) in [(15, true), (119, true), (125, false)] {
        let service = Service::new(Box::new(|_, _| b"1".to_vec()));
        let laptop = Laptop::new(&service);
        let (path, serves) = laptop.connect(WEAK_CELLULAR).await;
        for event in 0..20 {
            service.event("git-output-line", &format!("{event}"));
        }
        // The last ones are on their way when the link is lost.
        tokio::time::sleep(Duration::from_millis(201)).await;
        drop(path);
        assert!(!serves.await.unwrap().continued, "the first connection");
        for event in 20..30 {
            tokio::time::sleep(Duration::from_secs(away) / 10).await;
            service.event("git-output-line", &format!("{event}"));
        }
        let (path, serves) = laptop.connect(WEAK_CELLULAR).await;
        service.event("git-output-line", "30");
        tokio::time::sleep(Duration::from_secs(5)).await;
        let events = laptop.window.events.lock().unwrap().clone();
        if continues {
            let all: Vec<String> = (0..=30).map(|event| event.to_string()).collect();
            assert_eq!(events, all, "{away} s");
        } else {
            assert_eq!(events.last().map(String::as_str), Some("30"), "{away} s");
            assert!(!events.contains(&"25".to_string()), "{away} s");
        }
        drop(path);
        assert_eq!(serves.await.unwrap().continued, continues, "{away} s");
    }
}

// RNC-FR-GVSU: the events that wait on a slow link do not grow without an end.
#[tokio::test(start_paused = true)]
async fn too_many_events_become_one_resync() {
    let service = Service::new(Box::new(|_, _| b"1".to_vec()));
    let laptop = Laptop::new(&service);
    let (_path, _serves) = laptop.connect(WEAK_CELLULAR).await;
    let line = |n: usize| format!("{n} {}", String::from_utf8(noise(1_000)).unwrap());
    for n in 0..500 {
        service.event("graduation-run-changed", "same");
        service.event("git-output-line", &line(n));
    }
    let equal = |events: &[String]| events.iter().filter(|event| *event == "same").count();
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(laptop.window.events.lock().unwrap().len() - 500, 1, "one of the equal ones");
    assert_eq!(laptop.window.resyncs.load(Ordering::SeqCst), 0);
    for n in 0..6_000 {
        service.event("git-output-line", &line(n));
    }
    service.event("graduation-run-changed", "same");
    tokio::time::sleep(Duration::from_secs(120)).await;
    assert_eq!(laptop.window.resyncs.load(Ordering::SeqCst), 1);
    assert_eq!(equal(&laptop.window.events.lock().unwrap()), 2, "a later one arrives");
}

/// Run records as the queue of a project gives them.
fn runs(state: &str) -> Vec<u8> {
    let mut all = Vec::new();
    for run in 0..33 {
        let noise = String::from_utf8(noise(30_000)).unwrap();
        let state = if run == 20 { state } else { "completed" };
        all.push(serde_json::json!({ "id": run, "state": state, "log": noise[run..] }));
    }
    serde_json::to_vec(&all).unwrap()
}

// RNC-FR-NDIK, RNC-FR-PSWO, RNC-FR-ZCFM, RNC-FR-XGUA: what both sides have does not go through
// the network again, for an answer and for a document.
#[tokio::test(start_paused = true)]
async fn only_the_difference_goes_through_the_network() {
    let reads = AtomicU64::new(0);
    let service = Service::new(Box::new(move |cmd, _| match cmd {
        "list_graduation_queue" => {
            runs(if reads.fetch_add(1, Ordering::SeqCst) == 0 { "working" } else { "blocked" })
        }
        _ => b"1".to_vec(),
    }));
    let laptop = Laptop::new(&service);
    let document = |text: &str| {
        let body = format!("{text}{}", String::from_utf8(noise(400_000)).unwrap());
        serde_json::json!({ "projectId": "/p", "id": "a.md", "body": body }).to_string()
    };
    // The bytes of the connection in which one thing happens.
    let traffic = |cmd: &'static str, body: String| {
        let laptop = &laptop;
        async move {
            let (path, serves) = laptop.connect(WEAK_CELLULAR).await;
            let reply = laptop.ask(cmd, body.into_bytes()).await.unwrap().unwrap();
            tokio::time::sleep(Duration::from_secs(1)).await;
            drop(path);
            let Traffic { sent_packed, received_packed, .. } = serves.await.unwrap().ended.traffic;
            (reply.body, sent_packed, received_packed)
        }
    };
    let (first, _, received) = traffic("list_graduation_queue", "{}".to_string()).await;
    assert!(first == runs("working") && received > 20_000, "{received}");
    let (second, _, received) = traffic("list_graduation_queue", "{}".to_string()).await;
    assert!(second == runs("blocked") && received < 20_000, "{received}");
    // The service forgot what it gave, so it gives all of it again.
    *service.sessions.lock().unwrap() = Sessions::default();
    let (third, _, received) = traffic("list_graduation_queue", "{}".to_string()).await;
    assert!(third == runs("blocked") && received > 20_000, "{received}");

    traffic("save_artifact_contents", document("one")).await;
    let (_, sent, _) = traffic("save_artifact_contents", document("two")).await;
    assert!(sent < 20_000, "{sent}");
    // The service forgot the document, so it asks for all of it.
    *service.sessions.lock().unwrap() = Sessions::default();
    let (_, sent, _) = traffic("save_artifact_contents", document("three")).await;
    assert!(sent > 300_000, "{sent}");
    let saved = service.ran.lock().unwrap();
    let saved: Vec<_> = saved.iter().filter(|(cmd, _)| cmd == "save_artifact_contents").collect();
    let expected = ["one", "two", "three"].map(document);
    assert!(saved.iter().map(|(_, body)| &body[..]).eq(expected.iter().map(|d| d.as_bytes())));
}

// RNC-FR-CKTB, RNC-FR-DWPX: after a sleep, a slow connection that answers stays, and
// one that does not answer ends soon.
#[tokio::test(start_paused = true)]
async fn a_look_ends_only_a_connection_that_is_gone() {
    let service = Service::new(Box::new(|_, _| noise(10 * MB)));
    let laptop = Laptop::new(&service);
    let slow = Network { delay: Duration::from_millis(900), ..WEAK_CELLULAR };
    let (_path, serves) = laptop.connect(slow).await;
    let _large = laptop.ask("read", b"{}".to_vec());
    tokio::time::sleep(Duration::from_secs(25)).await;
    assert!(*laptop.link.slow().borrow(), "{}", laptop.link.delay_ms());
    laptop.link.check();
    tokio::time::sleep(Duration::from_secs(20)).await;
    assert!(laptop.link.is_up());

    // The path takes the bytes, and nothing comes back.
    let service = Service::new(Box::new(|_, _| b"1".to_vec()));
    let deaf = Laptop::new(&service);
    let stops = Network { rate: 1_000_000, delay: Duration::from_millis(20), buffer: MB };
    let (path, gone) = deaf.connect(stops).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    path.vanish();
    deaf.link.check();
    let looked = Instant::now();
    assert_eq!(gone.await.unwrap().ended.why, "silent");
    assert!(looked.elapsed() < Duration::from_secs(6), "{:?}", looked.elapsed());
    drop(serves);
}
