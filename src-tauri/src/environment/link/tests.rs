//! The link of a laptop against a service that a test plays.

mod network;
mod slow;

use tokio::io::DuplexStream;

use super::*;
use crate::environment::tls::Identity;

/// The end of the service of one connection.
pub(crate) struct Service {
    pub inbox: Inbox<tokio::io::ReadHalf<DuplexStream>>,
    pub outbox: Outbox,
}

/// The writer has a half of the stream, so it must end too.
impl Drop for Service {
    fn drop(&mut self) {
        self.outbox.close();
    }
}

impl Service {
    /// The next request, past the signs of life.
    pub async fn asked(&mut self) -> Option<(String, String)> {
        loop {
            match self.inbox.receive().await.ok()?.0 {
                Message::Request { id, cmd, .. } => return Some((id, cmd)),
                _ => continue,
            }
        }
    }

    pub fn answer(&self, id: &str, value: Value) {
        let answer =
            Message::Answer { id: id.to_string(), ok: true, raw: false, base: None, from: 0 };
        self.outbox.send(answer, value.to_string().into_bytes());
    }
}

pub(crate) fn laptop() -> Laptop {
    Laptop { id: "l1".to_string(), name: "Laptop".to_string() }
}

/// A connection to a service that says `host`. It proves the id with `identity`.
pub(crate) async fn connection(
    identity: &Identity,
    host: Host,
) -> (Result<Greeted<tokio::io::ReadHalf<DuplexStream>>, LinkError>, Service) {
    let (near, far) = tokio::io::duplex(64 * 1024);
    let (reader, writer) = tokio::io::split(far);
    let outbox = Outbox::default();
    let mut service = Service { inbox: Inbox::new(reader, outbox.clone()), outbox };
    let writing = service.outbox.clone();
    tokio::spawn(async move { writing.write_to(writer).await });
    let greets = async {
        let Ok((Message::Hello { nonce, laptop, .. }, _)) = service.inbox.receive().await else {
            panic!("the laptop speaks first");
        };
        let proof = identity.prove(&nonce, &laptop.id).unwrap();
        service.outbox.send(Message::Welcome { host, proof, back: Back::default() }, Vec::new());
    };
    let (reader, writer) = tokio::io::split(near);
    let laptop = laptop();
    let (greeted, ()) =
        tokio::join!(greet(reader, writer, &laptop, None, ComesBack::default()), greets);
    (greeted, service)
}

fn host(identity: &Identity, run: &str) -> Host {
    Host { environment: identity.id(), run: run.to_string(), ..Default::default() }
}

struct Deaf;

impl Sink for Deaf {
    fn event(&self, _: &str, _: Option<&str>, _: Vec<u8>) {}
    fn channel(&self, _: &str, _: u32, _: bool, _: Vec<u8>) {}
    fn resync(&self) {}
    fn taken(&self, _: &str, _: &str) {}
    fn vault_key(&self, _: &str) {}
    fn port_data(&self, _: u64, _: Vec<u8>) {}
    fn port_closed(&self, _: u64) {}
}

// RNC-FR-PROV: a host that names the id of another environment is refused, before
// anything else goes to it.
#[tokio::test]
async fn a_service_with_the_id_of_another_one_is_refused() {
    let own = Identity::generate().unwrap();
    let other = Identity::generate().unwrap();
    assert!(connection(&own, host(&own, "r")).await.0.is_ok());
    let (refused, _service) = connection(&own, host(&other, "r")).await;
    assert_eq!(refused.err().map(|error| error.code).as_deref(), Some(ERR_IDENTITY));
}

// RNC-FR-ONCE: a request whose link is lost goes out again with the same id, and
// one that went to an earlier start of the service fails.
#[tokio::test]
async fn a_request_keeps_its_id_over_a_lost_link() {
    let identity = Identity::generate().unwrap();
    let link = std::sync::Arc::new(Link::default());
    let ask = || {
        let link = link.clone();
        tokio::spawn(async move { link.request("w", "save", Vec::new(), false, Vec::new()).await })
    };
    let serve = |greeted: Greeted<_>| {
        let link = link.clone();
        tokio::spawn(async move { link.serve(greeted, &Deaf).await })
    };

    let (greeted, mut service) = connection(&identity, host(&identity, "first")).await;
    let serving = serve(greeted.unwrap());
    link.come_up().await;
    let saved = ask();
    let (id, _) = service.asked().await.unwrap();
    drop(service);
    assert_eq!(serving.await.unwrap().why, "ended");

    let (greeted, mut service) = connection(&identity, host(&identity, "first")).await;
    let serving = serve(greeted.unwrap());
    assert_eq!(service.asked().await, Some((id.clone(), "save".to_string())));
    service.answer(&id, Value::from(1));
    assert_eq!(saved.await.unwrap().unwrap().body, b"1");

    let lost = ask();
    service.asked().await.unwrap();
    drop(service);
    serving.await.unwrap();
    let (greeted, _service) = connection(&identity, host(&identity, "second")).await;
    let _serving = serve(greeted.unwrap());
    assert_eq!(lost.await.unwrap().unwrap_err().code, ERR_RESTARTED);
}

// RNC-FR-DWPX: the limits of a slow connection, with the time in seconds.
#[tokio::test(start_paused = true)]
async fn a_slow_connection_is_named_for_a_while() {
    let began = Instant::now();
    let at = |seconds| began + Duration::from_secs(seconds);
    let ms = |ms| Some(Duration::from_millis(ms));
    let mut quality = Quality::default();
    for (second, delay, waits, delay_ms, slow) in [
        (0, ms(400), false, 400, false),
        (10, ms(404), false, 401, true),
        (20, ms(100), false, 325, true),
        (29, None, false, 325, true),
        (30, None, false, 325, false),
        (31, None, true, 325, true),
        (51, None, false, 325, false),
    ] {
        assert_eq!(quality.note(delay, waits, at(second)), slow, "second {second}");
        assert_eq!(quality.delay_ms, Some(delay_ms), "second {second}");
    }
}

// RNC-FR-JQOW: a service of another build gets the frames that each build reads. The
// laptop hears of a window that closed with no link when it is back (RNV-FR-DTCH).
#[tokio::test]
async fn another_build_gets_plain_frames() {
    let identity = Identity::generate().unwrap();
    for same in [false, true] {
        let mut host = host(&identity, "r");
        host.build = if same { BUILD_ID.to_string() } else { "another".to_string() };
        let (greeted, mut service) = connection(&identity, host).await;
        let link = std::sync::Arc::new(Link::default());
        link.detach("closed");
        service.inbox.trust();
        let serving = tokio::spawn({
            let link = link.clone();
            async move { link.serve(greeted.unwrap(), &Deaf).await }
        });
        link.come_up().await;
        let mut messages = Vec::new();
        for _ in 0..2 {
            messages.push(service.inbox.receive().await.unwrap().0);
        }
        assert!(messages.contains(&Message::Detach { window: "closed".to_string() }));
        assert_eq!(service.inbox.saw_new_frames(), same);
        drop(service);
        serving.await.unwrap();
    }
}

// RNC-FR-WAIT: the sentence says if the command possibly ran.
#[tokio::test(start_paused = true)]
async fn a_request_with_no_link_fails_in_time() {
    let identity = Identity::generate().unwrap();
    for (was_sent, code) in [(false, ERR_DISCONNECTED), (true, ERR_UNKNOWN)] {
        let link = Link::default();
        let ask = async { link.request("w", "save", Vec::new(), false, Vec::new()).await };
        let breaks = async {
            if was_sent {
                let (greeted, mut service) = connection(&identity, host(&identity, "r")).await;
                let hears = async {
                    service.asked().await.unwrap();
                    drop(service);
                };
                tokio::join!(link.serve(greeted.unwrap(), &Deaf), hears);
            }
            Instant::now()
        };
        let (answer, lost) = tokio::join!(ask, breaks);
        assert_eq!(answer.unwrap_err().code, code);
        assert_eq!(lost.elapsed().as_secs(), NO_LINK_LIMIT.as_secs());
    }
}
