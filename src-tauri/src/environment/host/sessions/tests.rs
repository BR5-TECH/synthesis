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
    let comes_back = ComesBack { session: app.to_string(), heard, attempt: now };
    let welcome = |back: Back| Message::Whole { id: format!("{back:?}") };
    (sessions.join(session, &comes_back, now, welcome), outbox)
}

fn asker(id: &str) -> Asker {
    let (laptop, id) = ("one".to_string(), id.to_string());
    Asker { laptop, caller: None, id, has: None }
}

/// The messages that a connection sends.
async fn sent(outbox: &Outbox) -> Vec<Message> {
    outbox.close();
    let mut bytes = Vec::new();
    outbox.write_to(&mut bytes).await.unwrap();
    let mut inbox = crate::environment::protocol::Inbox::new(&bytes[..], Outbox::default());
    inbox.trust();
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
    assert!(back.continued);
    assert_eq!([&hangs, &other, &now].map(Outbox::is_closed), [true, false, false]);
    // One that was started before and comes later was given up.
    let started = |attempt| ComesBack { session: "a".to_string(), heard: 0, attempt };
    assert!(sessions.is_given_up("one", &started(4)) && !sessions.is_given_up("one", &started(6)));
    assert!(!sessions.is_given_up("two", &started(4)));
    // The end of the earlier one comes later, and changes nothing.
    assert_eq!(sessions.leave(one.session, 9), None);
    assert!(sessions.is_live(back.session));
    let sessions = Mutex::new(sessions);
    let request = |session| accept(&sessions, session, ("a-1", "w", &None), b"{}".to_vec(), false);
    assert_eq!(request(one.session), None, "it is over");
    assert_eq!(request(back.session), Some(b"{}".to_vec()));
    assert_eq!(request(back.session), None, "it runs");
    // The answer goes to the application that asked.
    finish(&sessions, 6, &asker("a-1"), (true, false, b"1".to_vec()));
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

// RNC-FR-ERJA, RNC-FR-HMQE: what is kept for a laptop that is away, and for how long.
#[test]
fn what_is_kept_has_limits() {
    const MB: usize = 1024 * 1024;
    let minutes = |minutes: u64| minutes * 60_000;
    for (name, away, parts, events, continued, kept) in [
        ("a short break", minutes(1), vec![MB], MB, true, vec![MB]),
        ("a longer one", minutes(3), vec![MB], 0, false, vec![MB]),
        ("a long one", minutes(10), vec![MB], 0, false, vec![]),
        ("many events", minutes(1), vec![], 5 * MB, false, vec![]),
        ("large parts", minutes(1), vec![40 * MB, 30 * MB], 0, true, vec![30 * MB]),
    ] {
        let mut sessions = Sessions::default();
        let (one, _) = join(&mut sessions, "one", "a", 0, 0);
        sessions.know_window(one.session, "w");
        let request = |n: usize, size: &usize| {
            let message = Message::Request {
                id: format!("a-{n}"),
                window: "w".to_string(),
                cmd: "save".to_string(),
                raw: false,
                headers: Vec::new(),
                has: None,
                base: None,
            };
            (message, vec![0; *size])
        };
        let parcels = parts.iter().enumerate().map(|(n, size)| request(n, size)).collect();
        sessions.callers.get_mut("one/a").unwrap().keep_parts(parcels, 0);
        sessions.leave(one.session, 0);
        for _ in 0..events / MB {
            sessions.event("git-output-line", None, &"x".repeat(MB), 1);
        }
        let (back, _) = join(&mut sessions, "one", "a", 0, away);
        assert_eq!(back.continued, continued, "{name}");
        let parts = sessions.callers["one/a"].parts.values().map(|part| part.body.len());
        assert_eq!(parts.collect::<Vec<_>>(), kept, "{name}");
    }
}

// RNC-FR-LVHY, RNC-FR-ERJA: an answer that is gone is said whole, also to a laptop
// that has the first bytes of it.
#[tokio::test]
async fn an_answer_that_is_gone_is_said_whole() {
    let mut sessions = Sessions::default();
    let (one, _) = join(&mut sessions, "one", "a", 0, 0);
    let sessions = Mutex::new(sessions);
    accept(&sessions, one.session, ("a-1", "w", &None), Vec::new(), false).unwrap();
    finish(&sessions, 0, &asker("a-1"), (true, true, vec![7; 100_000]));
    let mut sessions = sessions.into_inner().unwrap();
    sessions.leave(one.session, 0);
    let (_, outbox) = join(&mut sessions, "one", "a", 0, 10 * 60_000);
    assert!(sessions.again("one", "a-1", 20));
    let messages = sent(&outbox).await;
    let is_whole =
        |message: &Message| matches!(message, Message::Answer { ok: false, from: 0, .. });
    assert!(messages.iter().any(is_whole), "{messages:?}");
}

// RNC-FR-HELO, RNC-FR-ONCE: the first message stays small, however many answers wait.
// The answers of an application that does not come back go after some days.
#[tokio::test]
async fn many_answers_that_wait_do_not_stop_a_laptop() {
    const DAY: u64 = 24 * 60 * 60_000;
    let mut sessions = Sessions::default();
    let (one, _) = join(&mut sessions, "one", "a", 0, 0);
    for n in 0..2_000 {
        sessions.answers.ask("one", &format!("a-{n}"));
        let answer = Answer { ok: true, raw: false, base: None, body: Body::default() };
        sessions.answers.done(0, "one", &format!("a-{n}"), answer);
    }
    sessions.leave(one.session, 0);
    let (session, outbox) = session("one");
    let comes_back = ComesBack { session: "a".to_string(), heard: 0, attempt: 0 };
    let welcome =
        |back| Message::Welcome { host: Default::default(), proof: Default::default(), back };
    let joined = sessions.join(session, &comes_back, 3 * DAY, welcome);
    outbox.close();
    let mut bytes = Vec::new();
    outbox.write_to(&mut bytes).await.unwrap();
    let mut inbox = crate::environment::protocol::Inbox::new(&bytes[..], Outbox::default());
    let (message, _) = inbox.receive().await.unwrap();
    assert!(matches!(message, Message::Welcome { back, .. } if back.known.len() == MOST_KNOWN));
    assert!(sessions.answers.has("one", "a-1999"), "a laptop can sleep for days");
    sessions.leave(joined.session, 3 * DAY);
    sessions.sweep(11 * DAY);
    assert!(sessions.answers.known("one").is_empty());
}
