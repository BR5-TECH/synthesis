//! The tests of `RMA-remote-agents.md` through the operations, against a mock
//! server.

pub(crate) mod server;
pub(crate) mod world;

use serde_json::{json, Value};
use sha2::Digest as _;

use self::server::{MockServer, Reply, Request};
use self::world::World;
use super::config::{self, AgentSetting};
use super::{Approval, Reason, RemoteAgents, Trust};

/// The longest wait of a test for an event. A pass never takes it.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(30);
const TOKEN: &str = "remote-TEST-TOKEN-0123456789";

/// A card like the one of a workflow gateway.
fn gateway_card(base: &str) -> Value {
    json!({
        "name": "Workflow gateway",
        "description": "Runs workflows.",
        "supportedInterfaces": [{
            "url": format!("{base}/a2a"),
            "protocolBinding": "HTTP+JSON",
            "protocolVersion": "1.1",
        }],
        "capabilities": { "streaming": true },
        "securitySchemes": { "bearer": { "httpAuthSecurityScheme": { "scheme": "Bearer" } } },
        "securityRequirements": [{ "schemes": { "bearer": { "list": [] } } }],
        "defaultInputModes": ["text/plain"],
        "defaultOutputModes": ["text/plain"],
        "skills": [
            { "id": "report", "name": "Report", "description": "Writes a report." },
            { "id": "review", "name": "Review", "description": "Reviews a text." },
        ],
        "aFieldThatIsNotKnown": { "kept": false },
    })
}

fn sha256(bytes: &[u8]) -> String {
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// An open card at the standard path, and `elsewhere` for each other path.
fn card_server(elsewhere: u16) -> MockServer {
    MockServer::start(move |base, request: &Request| match request.path.as_str() {
        "/.well-known/agent-card.json" => Reply::Json(gateway_card(base)),
        _ => Reply::Status(elsewhere),
    })
}

// RMA-FR-XHPO, RMA-FR-VDMT, RMA-FR-HPKU, RMA-FR-NAIL, RMA-FR-LCZM,
// RMA-FR-YBDR: the base address of an agent gives one agent for each skill. A
// new agent is on and asks first. An agent that needs a token is offered only
// with one, and an agent that is off is not offered.
#[test]
fn a_gateway_card_gives_one_agent_for_each_skill() {
    // RMA-FR-XHPO: the card is found also where the base URL is protected.
    for base_status in [401, 403, 404] {
        a_gateway_card_behind(base_status);
    }
}

fn a_gateway_card_behind(base_status: u16) {
    let server = card_server(base_status);
    let world = World::new();
    let id = world.add(&server.url, None);
    let context = world.context();
    let listed = context.list(&Default::default()).unwrap();
    let states: Vec<_> = listed[0]
        .agents
        .iter()
        .map(|a| (a.key.as_str(), a.enabled, a.approval, a.reason))
        .collect();
    let needs = Some(Reason::NeedsToken);
    assert_eq!(
        states,
        [
            ("Workflow gateway/report", true, Approval::Ask, needs),
            ("Workflow gateway/review", true, Approval::Ask, needs),
        ]
    );
    assert!(context.offered().unwrap().is_empty());

    context.set_token(&id, TOKEN).unwrap();
    let offered = context.offered().unwrap();
    let ids: Vec<&str> = offered.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["workflow-gateway-report", "workflow-gateway-review"]);

    let off = AgentSetting { enabled: false, approval: Approval::Auto };
    context.set_setting(&id, "Workflow gateway/report", off).unwrap();
    let ids: Vec<String> = context.offered().unwrap().into_iter().map(|o| o.id).collect();
    assert_eq!(ids, ["workflow-gateway-review"]);
    assert_eq!(context.set_setting(&id, "nobody/", off), Err("agent_not_found".to_string()));
}

// RMA-FR-DKIS: a change that comes while an address is read starts one more
// read, with the new token.
#[test]
fn a_change_during_a_read_starts_one_more_read() {
    let (arrived, has_arrived) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let released = std::sync::Mutex::new(released);
    let held = std::sync::atomic::AtomicBool::new(true);
    let server = MockServer::start(move |base, _| {
        if held.swap(false, std::sync::atomic::Ordering::SeqCst) {
            arrived.send(()).unwrap();
            let _ = released.lock().unwrap().recv_timeout(PATIENCE);
        }
        Reply::Json(gateway_card(base))
    });
    let world = World::new();
    let id = world.context().add(&server.url, None).unwrap();
    let secrets = world.secrets.clone();
    let registry = RemoteAgents::new(std::sync::Arc::new(move |_| secrets.clone()));

    assert!(registry.claim_read(&id));
    std::thread::scope(|scope| {
        scope.spawn(|| {
            registry.run_read(&id, || {
                world.context().read(&id).unwrap();
            })
        });
        has_arrived.recv_timeout(PATIENCE).expect("the held read");
        world.context().set_token(&id, TOKEN).unwrap();
        assert!(!registry.claim_read(&id));
        release.send(()).unwrap();
    });

    let sent: Vec<_> = server.requests().into_iter().map(|r| r.authorization).collect();
    assert_eq!(sent, [None, Some(format!("Bearer {TOKEN}"))]);
    assert!(registry.reading().is_empty());
}

// RMA-FR-EXUI, RMA-FR-GDYU, RMA-FR-EYRV: an address that a pull brought gets no
// request and no token until the author trusts it. A change of its URL asks
// again, and drops the token.
#[test]
fn nothing_goes_to_an_address_that_is_not_trusted() {
    let server = card_server(404);
    let world = World::new();
    config::add(&world.root(), "ra-pulled", &server.url).unwrap();
    let context = world.context();
    let auto = AgentSetting { enabled: true, approval: Approval::Auto };
    config::set_setting(&world.root(), "ra-pulled", "Workflow gateway/report", auto).unwrap();

    assert_eq!(context.read("ra-pulled"), Ok(None));
    assert_eq!(context.set_token("ra-pulled", TOKEN), Err("address_untrusted".to_string()));
    let listed = context.list(&Default::default()).unwrap();
    assert_eq!((listed[0].trust, listed[0].has_token), (Trust::Untrusted, false));
    assert!(context.offered().unwrap().is_empty());
    assert!(context.token_for("ra-pulled", &server.url).is_err());
    assert!(server.requests().is_empty());

    let wrong = context.trust("ra-pulled", "https://other.example", None);
    assert_eq!(wrong, Err("address_changed".to_string()));
    context.trust("ra-pulled", &server.url, None).unwrap();
    context.set_token("ra-pulled", TOKEN).unwrap();
    context.read("ra-pulled").unwrap();
    assert_eq!(context.offered().unwrap().len(), 2);
    // RMA-FR-TWQB: a token goes to a trusted origin alone.
    assert_eq!(context.token_for("ra-pulled", &server.url), Ok(Some(TOKEN.to_string())));
    assert!(context.token_for("ra-pulled", "https://other.example/a2a").is_err());

    // A pull changes the address.
    config::set_url(&world.root(), "ra-pulled", "https://moved.example").unwrap();
    assert!(context.offered().unwrap().is_empty());
    context.trust("ra-pulled", "https://moved.example", None).unwrap();
    // RMA-FR-TWQB: the same host with no encryption is another origin.
    assert!(context.token_for("ra-pulled", "http://moved.example/a2a").is_err());
    assert!(!context.list(&Default::default()).unwrap()[0].has_token);
}

// RMA-FR-TWQB, RMA-FR-RWEG: a card and a link on another origin get no request
// and no token until the author trusts that origin too.
#[test]
fn another_origin_needs_its_own_trust() {
    let other =
        MockServer::start(|base, _| Reply::Bytes(serde_json::to_vec(&gateway_card(base)).unwrap()));
    // RMA-FR-RWEG: a link gives a card only where its digest agrees.
    let bytes = serde_json::to_vec(&gateway_card(&other.url)).unwrap();
    let digest = format!("sha256:{}", sha256(&bytes));
    let linked = format!("{}/card.json", other.url);
    let moved = format!("{}/a2a", other.url);
    let server = MockServer::start(move |base, _| {
        let mut card = gateway_card(base);
        card["name"] = json!("Moved");
        card["supportedInterfaces"][0]["url"] = json!(moved);
        let artifact = json!({ "urls": [linked], "digest": digest });
        let module = json!({ "name": "a2a", "artifact": artifact });
        let record = json!({ "name": "record", "schema_version": "1.0.0", "modules": [module] });
        Reply::Json(json!([card, record]))
    });
    let world = World::new();
    let id = world.add(&server.url, Some(TOKEN));
    let context = world.context();
    let listed = context.list(&Default::default()).unwrap();
    let states: Vec<_> = listed[0].agents.iter().map(|a| (a.reason, a.origin.clone())).collect();
    assert_eq!(states, vec![(Some(Reason::UntrustedHost), Some(other.url.clone())); 3]);
    assert!(context.offered().unwrap().is_empty());
    assert!(other.requests().is_empty());

    context.trust(&id, &server.url, Some(&other.url)).unwrap();
    context.read(&id).unwrap();
    assert_eq!(context.offered().unwrap().len(), 4);
    assert!(!other.requests().is_empty());
}

// RMA-FR-ULMT, RMA-FR-BRNW: a redirect to another origin, as from http to
// https, is not followed, and the address says so.
#[test]
fn an_address_that_redirects_to_another_origin_says_so() {
    let other = card_server(404);
    let target = other.url.clone();
    // Each path redirects, or only the card at the standard path.
    let server = MockServer::start(move |_, request| match request.path.as_str() {
        "/card-alone" => Reply::Status(404),
        _ => Reply::Redirect(target.clone()),
    });
    for path in ["", "/card-alone"] {
        let world = World::new();
        world.add(&format!("{}{path}", server.url), Some(TOKEN));
        let listed = world.context().list(&Default::default()).unwrap();
        assert_eq!(listed[0].error.map(|e| e.code()), Some("redirected"), "{path}");
    }
    assert!(other.requests().is_empty());
}

// RMA-FR-HZWM, RMA-FR-JKFE: a plain address from a pull works after the author
// trusts it. A URL that is not valid is never trusted.
#[test]
fn a_plain_address_from_a_pull_waits_for_trust() {
    let world = World::new();
    let url = "http://gateway.example.com/catalog";
    config::add(&world.root(), "ra-plain", url).unwrap();
    let context = world.context();
    assert!(context.token_for("ra-plain", url).is_err());
    context.trust("ra-plain", url, None).unwrap();
    assert_eq!(context.token_for("ra-plain", url), Ok(None));

    let broken = "http://user:pw@gateway.example.com";
    config::add(&world.root(), "ra-broken", broken).unwrap();
    assert_eq!(context.trust("ra-broken", broken, None), Err("invalid_url".to_string()));
}

// RMA-FR-SHZC: a token that is given with the address goes with the first
// request. A token or a URL that is refused adds no address and keeps no token.
#[test]
fn a_new_address_is_read_with_its_token_or_is_not_added() {
    let server = card_server(404);
    let world = World::new();
    let context = world.context();
    let add = |url: &str, token: &str| context.add(url, Some(token));
    assert_eq!(add(&server.url, "two words"), Err("token_malformed".to_string()));
    assert_eq!(add("gateway.example.com", TOKEN), Err("invalid_url".to_string()));
    world.secrets.lock_out(true);
    assert_eq!(add(&server.url, TOKEN), Err("keychain_unavailable".to_string()));
    world.secrets.lock_out(false);
    assert!(context.addresses().unwrap().is_empty());
    assert_eq!(world.secrets.len(), 0);

    let id = add(&server.url, TOKEN).unwrap();
    context.read(&id).unwrap();
    let sent: Vec<_> = server.requests().into_iter().map(|r| r.authorization).collect();
    assert!(!sent.is_empty());
    assert!(sent.iter().all(|a| *a == Some(format!("Bearer {TOKEN}"))), "{sent:?}");
    assert_eq!(context.offered().unwrap().len(), 2);

    assert_eq!(add(&server.url, "another-token"), Err("duplicate_url".to_string()));
    assert_eq!(world.secrets.len(), 1);
}

// RMA-FR-CJUG, RMA-FR-ULMT: a list of cards gives all its agents. A read that
// fails shows the cause and keeps the agents of the last read.
#[test]
fn a_list_of_cards_gives_each_agent_and_a_failed_read_keeps_them() {
    let broken = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = broken.clone();
    let server = MockServer::start(move |base, _| {
        if flag.load(std::sync::atomic::Ordering::SeqCst) {
            return Reply::Status(401);
        }
        let mut second = gateway_card(base);
        second["name"] = json!("Translator");
        second["skills"] = json!([]);
        second["securityRequirements"] = json!([]);
        Reply::Json(json!([gateway_card(base), second]))
    });
    let world = World::new();
    let id = world.add(&server.url, Some(TOKEN));
    let context = world.context();
    let names = |context: &crate::remote_agents::operations::Context<'_>| {
        let listed = context.list(&Default::default()).unwrap();
        listed[0].agents.iter().map(|a| a.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(&context), ["Report", "Review", "Translator"]);
    let read = server.requests();
    assert_eq!(read[0].authorization.as_deref(), Some(format!("Bearer {TOKEN}").as_str()));
    assert_eq!(read[0].version.as_deref(), Some("1.0"));

    broken.store(true, std::sync::atomic::Ordering::SeqCst);
    context.read(&id).unwrap();
    let listed = context.list(&Default::default()).unwrap();
    assert_eq!(listed[0].error.map(|e| e.code()), Some("rejected"));
    assert_eq!(names(&context), ["Report", "Review", "Translator"]);
}
