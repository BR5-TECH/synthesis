//! The tests of the definition, trust, and levels of
//! `RAC-remote-agent-conversations.md`.

use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::{ConversationSetting, Level, Unavailable};
use crate::remote_agents::operations::Context;
use crate::remote_agents::tests::server::{MockServer, Reply};
use crate::remote_agents::tests::world::World;

/// A card with two skills, and with these further interfaces.
fn card(base: &str, agui: &[(&str, &str)]) -> Value {
    let mut interfaces = vec![json!({
        "url": format!("{base}/a2a"),
        "protocolBinding": "HTTP+JSON",
        "protocolVersion": "1.0",
    })];
    interfaces.extend(agui.iter().map(|(binding, version)| {
        json!({
            "url": format!("{base}/agui"),
            "protocolBinding": binding,
            "protocolVersion": version,
        })
    }));
    json!({
        "name": "Analyst",
        "description": "Analyses.",
        "supportedInterfaces": interfaces,
        "capabilities": {},
        "defaultInputModes": ["text/plain"],
        "defaultOutputModes": ["text/plain"],
        "skills": [
            { "id": "one", "name": "One", "description": "One." },
            { "id": "two", "name": "Two", "description": "Two." },
        ],
    })
}

/// A server of one card, which the test can change.
fn server(card_of: Arc<Mutex<Value>>) -> MockServer {
    MockServer::start(move |base, request| match request.path.as_str() {
        "/.well-known/agent-card.json" => {
            let card = card_of.lock().unwrap().clone();
            Reply::Json(serde_json::from_str(&card.to_string().replace("BASE", base)).unwrap())
        }
        _ => Reply::Status(404),
    })
}

fn setting(nickname: &str, level: Level) -> ConversationSetting {
    ConversationSetting {
        card_key: "Analyst".into(),
        enabled: true,
        nickname: nickname.into(),
        title: "Analyst".into(),
        level,
    }
}

/// The interfaces of a card, the reason it can not answer, and the refusal of
/// turning it on.
type Row = (&'static [(&'static str, &'static str)], Option<Unavailable>, Option<String>);

// RAC-FR-TCIA, RAC-FR-XZIY, RAC-FR-QGJE: one card is one agent, and only a card
// that offers AG-UI 1.0 or 1.1 can be turned on.
#[test]
fn only_a_card_that_offers_agui_can_be_turned_on() {
    let no_agui = Some("no_agui".to_string());
    let rows: [Row; 4] = [
        (&[("AG-UI", "1.0")], None, None),
        (&[("AG-UI", "1.1")], None, None),
        (&[("AG-UI", "2.0")], Some(Unavailable::AguiVersionUnsupported), no_agui.clone()),
        (&[], Some(Unavailable::NoAgui), no_agui),
    ];
    for (interfaces, reason, refusal) in rows {
        let server = server(Arc::new(Mutex::new(card("BASE", interfaces))));
        let world = World::new();
        let id = world.add(&server.url, None);
        let context = world.context();
        let set = context.set_conversation(&id, setting("analyst", Level::Talk), &[]);
        assert_eq!(set.err(), refusal, "{interfaces:?}");
        let listed = context.list(&Default::default()).unwrap();
        let states: Vec<_> =
            listed[0].conversations.iter().map(|c| (c.card_name.as_str(), c.reason)).collect();
        assert_eq!(states, [("Analyst", reason)], "{interfaces:?}");
    }
}

// RAC-FR-JQZC: a nickname is unique among all agents of the project.
#[test]
fn a_nickname_of_another_agent_is_refused() {
    let server = server(Arc::new(Mutex::new(card("BASE", &[("AG-UI", "1.0")]))));
    let world = World::new();
    let first = world.add(&server.url, None);
    let second = world.add(&format!("{}/", server.url.replace("127.0.0.1", "localhost")), None);
    let context = world.context();
    context.set_conversation(&first, setting("sage", Level::Talk), &[]).unwrap();
    let local = ["Rex".to_string()];
    for (nickname, refusal) in [
        ("rex", "nickname_taken"),
        ("Sage", "nickname_taken"),
        ("all", "nickname_reserved"),
        ("two words", "nickname_invalid"),
        ("", "nickname_empty"),
    ] {
        let set = context.set_conversation(&second, setting(nickname, Level::Talk), &local);
        assert_eq!(set, Err(refusal.to_string()), "{nickname}");
    }
    // The own nickname is free for the card that holds it.
    context.set_conversation(&first, setting("sage", Level::Read), &local).unwrap();
}

// RAC-FR-XDSM, RAC-FR-XZPM, RAC-FR-MVLA, RAC-FR-LPIS: a second computer gets
// the definition with the project. It calls nothing before it trusts the
// address, and a level above Talk has no effect before the author accepts it.
#[test]
fn a_pulled_level_has_no_effect_before_the_author_accepts_it() {
    let server = server(Arc::new(Mutex::new(card("BASE", &[("AG-UI", "1.0")]))));
    let first = World::new();
    let id = first.add(&server.url, None);
    first.context().set_conversation(&id, setting("sage", Level::Read), &[]).unwrap();
    assert_eq!(first.context().callees().unwrap()[0].effective, Level::Read);

    let second = World::new();
    let context = Context {
        root: first.root(),
        store: second.store(),
        key: "project".into(),
        settings: &second.settings,
        tokens: second.secrets.clone(),
    };
    let state = |context: &Context| {
        let callee = context.callees().unwrap().remove(0);
        (callee.nickname, callee.level, callee.effective, callee.reason)
    };
    let sage = |effective, reason| ("sage".to_string(), Level::Read, effective, reason);
    let requests = server.requests().len();
    assert_eq!(context.read(&id).unwrap(), None);
    assert_eq!(server.requests().len(), requests, "nothing is sent to an untrusted address");
    assert_eq!(state(&context), sage(Level::Talk, Some(Unavailable::AddressUntrusted)));
    let refused = context.accept_level(&id, "Analyst", Level::Read);
    assert_eq!(refused, Err("address_untrusted".to_string()));

    let url = context.address(&id).unwrap().url;
    context.trust(&id, &url, None).unwrap();
    context.read(&id).unwrap();
    assert_eq!(state(&context), sage(Level::Talk, None));
    let changed = context.accept_level(&id, "Analyst", Level::Propose);
    assert_eq!(changed, Err("level_changed".to_string()));
    context.accept_level(&id, "Analyst", Level::Read).unwrap();
    assert_eq!(state(&context), sage(Level::Read, None));

    // RAC-FR-MVLA: an accepted level is of one URL.
    let moved = url.replace("127.0.0.1", "localhost");
    first.context().update(&id, &moved).unwrap();
    context.trust(&id, &moved, None).unwrap();
    assert_eq!(state(&context).2, Level::Talk);
}

// RAC-FR-KBBW, RAC-FR-BGYX: the definition stays when the card can not answer.
#[test]
fn a_card_that_is_gone_keeps_its_definition_and_says_why() {
    let card_of = Arc::new(Mutex::new(card("BASE", &[("AG-UI", "1.1")])));
    let server = server(card_of.clone());
    let world = World::new();
    let id = world.add(&server.url, None);
    let context = world.context();
    context.set_conversation(&id, setting("sage", Level::Talk), &[]).unwrap();
    assert_eq!(context.callees().unwrap()[0].reason, None);

    card_of.lock().unwrap()["name"] = json!("Another agent");
    context.read(&id).unwrap();
    let callee = context.callees().unwrap().remove(0);
    assert_eq!((callee.nickname.as_str(), callee.reason), ("sage", Some(Unavailable::NotListed)));
    let listed = context.list(&Default::default()).unwrap();
    let rows: Vec<_> =
        listed[0].conversations.iter().map(|c| (c.card_key.as_str(), c.enabled)).collect();
    assert_eq!(rows, [("Another agent", false), ("Analyst", true)]);
}

// RAC-FR-TNJV, RAC-FR-ALIZ, RAC-FR-BGYX: the AG-UI address needs a trusted
// origin, and the token that its card requires.
#[test]
fn a_card_that_needs_more_trust_or_a_token_says_why() {
    let bearer = json!({ "httpAuthSecurityScheme": { "scheme": "Bearer" } });
    let oauth = json!({ "oauth2SecurityScheme": {} });
    for (url, scheme, reason) in [
        (Some("https://elsewhere.example/agui"), None, Unavailable::UntrustedHost),
        (None, Some(bearer), Unavailable::NeedsToken),
        (None, Some(oauth), Unavailable::AuthUnsupported),
    ] {
        let mut card = card("BASE", &[("AG-UI", "1.0")]);
        if let Some(url) = url {
            card["supportedInterfaces"][1]["url"] = json!(url);
        }
        if let Some(scheme) = scheme {
            card["securitySchemes"] = json!({ "s": scheme });
            card["securityRequirements"] = json!([{ "schemes": { "s": { "list": [] } } }]);
        }
        let server = server(Arc::new(Mutex::new(card)));
        let world = World::new();
        let id = world.add(&server.url, None);
        let context = world.context();
        context.set_conversation(&id, setting("sage", Level::Talk), &[]).unwrap();
        assert_eq!(context.callees().unwrap()[0].reason, Some(reason));
    }
}

// RAC-FR-QGJE: two cards with one name are told apart by their AG-UI address.
#[test]
fn two_cards_with_one_name_are_two_agents() {
    let server = MockServer::start(|base, _| {
        let second = card(&format!("{base}/second"), &[("AG-UI", "1.0")]);
        Reply::Json(json!([card(base, &[("AG-UI", "1.0")]), second]))
    });
    let world = World::new();
    world.add(&server.url, None);
    let listed = world.context().list(&Default::default()).unwrap();
    let keys: Vec<_> = listed[0].conversations.iter().map(|c| c.card_key.clone()).collect();
    let key = |path: &str| format!("Analyst@{}{path}/agui", server.url);
    assert_eq!(keys, [key(""), key("/second")]);
}

// RAC-FR-SBKJ: the removal of an address removes the settings of its cards.
#[test]
fn a_removed_address_leaves_no_conversation_setting() {
    let server = server(Arc::new(Mutex::new(card("BASE", &[("AG-UI", "1.0")]))));
    let world = World::new();
    let id = world.add(&server.url, None);
    let context = world.context();
    context.set_conversation(&id, setting("sage", Level::Talk), &[]).unwrap();
    context.remove(&id).unwrap();
    world.add(&server.url, None);
    assert!(context.callees().unwrap().is_empty());
}
