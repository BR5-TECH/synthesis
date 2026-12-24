use super::*;

fn session(laptop: &str) -> (Session, Outbox) {
    let outbox = Outbox::default();
    let laptop = Laptop { id: laptop.to_string(), name: laptop.to_uppercase() };
    (Session::new(laptop, outbox.clone(), Partials::default()), outbox)
}

fn join(
    sessions: &mut Sessions,
    laptop: &str,
    app: &str,
    heard: u64,
    now: u64,
) -> (Joined, Outbox) {
    let (session, outbox) = session(laptop);
    let comes_back = ComesBack { session: app.to_string(), heard };
    let welcome = |back: Back| Message::Whole { id: format!("{back:?}") };
    (sessions.join(session, &comes_back, now, welcome), outbox)
}

/// The messages that a connection sends.
async fn sent(outbox: &Outbox) -> Vec<Message> {
    outbox.close();
    let mut bytes = Vec::new();
    outbox.write_to(&mut bytes).await.unwrap();
    let mut inbox = crate::environment::protocol::Inbox::new(&bytes[..], Outbox::default());
    let mut messages = Vec::new();
    while let Ok((message, _)) = inbox.receive().await {
        messages.push(message);
    }
    messages.split_off(1)
}

// RNC-FR-TAKE, RNC-FR-HMQE: one laptop at a time shows a project. A laptop that was
// away in the meantime does not go on as if nothing happened.
#[tokio::test]
async fn a_project_has_one_laptop() {
    for away in [false, true] {
        let mut sessions = Sessions::default();
        let (one, first) = join(&mut sessions, "one", "a", 0, 0);
        sessions.know_window(one.session, "w");
        sessions.show("one", "w", "/p");
        if away {
            let left = Left { laptop: "one".to_string(), windows: vec!["w".to_string()] };
            assert_eq!(sessions.leave(one.session, 10), Some(left));
        }
        let (two, _) = join(&mut sessions, "two", "b", 0, 20);
        sessions.know_window(two.session, "x");
        sessions.show("two", "x", "/p");
        let shown: Vec<_> = sessions.showing("/p").map(|s| s.laptop.name.clone()).collect();
        assert_eq!(shown, ["TWO"]);
        if away {
            let (back, _) = join(&mut sessions, "one", "a", 0, 30);
            assert!(!back.continued);
        } else {
            let taken = Message::Taken { window: "w".to_string(), by: "TWO".to_string() };
            assert_eq!(sent(&first).await, [taken]);
        }
    }
}

// RNC-FR-UFBV, RNC-FR-HMQE: a new connection ends the earlier one of the same
// application, and not that of another one on the same laptop.
#[tokio::test]
async fn a_new_connection_takes_the_place_of_the_earlier_one() {
    let mut sessions = Sessions::default();
    let (one, hangs) = join(&mut sessions, "one", "a", 0, 0);
    let (_, other) = join(&mut sessions, "one", "b", 0, 0);
    sessions.know_window(one.session, "w");
    let (back, now) = join(&mut sessions, "one", "a", 0, 5);
    let ended = Left { laptop: "one".to_string(), windows: vec!["w".to_string()] };
    assert_eq!((back.ended, back.continued), (Some(ended), true));
    assert_eq!([&hangs, &other, &now].map(Outbox::is_closed), [true, false, false]);
    // The end of the earlier one comes later, and changes nothing.
    assert_eq!(sessions.leave(one.session, 9), None);
    assert!(sessions.is_live(back.session));
    let request = |sessions: &mut Sessions, session| {
        sessions.request(session, "a-1", &None, b"{}".to_vec(), false)
    };
    assert_eq!(request(&mut sessions, one.session), Request::Nothing, "it is over");
    assert_eq!(request(&mut sessions, back.session), Request::Run(b"{}".to_vec()));
    // The answer goes to the application that asked.
    sessions.done(6, None, "one", "a-1", None, (true, false, b"1".to_vec()));
    let is_answer = |message: &Message| matches!(message, Message::Answer { .. });
    assert!(sent(&now).await.iter().any(is_answer));
    assert!(!sent(&other).await.iter().any(is_answer));
}

// RNV-FR-NTFY: a notification does not wait for a laptop that is away. Other events
// do, for the projects that its windows show.
#[tokio::test]
async fn the_events_for_a_laptop_that_is_away() {
    let mut sessions = Sessions::default();
    let (one, _) = join(&mut sessions, "one", "a", 0, 0);
    sessions.know_window(one.session, "w");
    sessions.show("one", "w", "/p");
    sessions.leave(one.session, 10);
    sessions.event(NOTIFICATION, None, "{}", 11);
    sessions.event("drafts-changed", Some("/other"), "{}", 12);
    sessions.event("drafts-changed", Some("/p"), "{}", 13);
    let (back, outbox) = join(&mut sessions, "one", "a", 0, 14);
    assert!(back.continued);
    let project = Some("/p".to_string());
    let event = Message::Event { name: "drafts-changed".to_string(), project, number: 1 };
    assert_eq!(sent(&outbox).await, [event]);
}
