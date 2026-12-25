use super::*;

fn answer(id: &str) -> Message {
    Message::Answer { id: id.to_string(), ok: true, raw: true, base: None, from: 0 }
}

// RNC-FR-STRM: every message arrives whole, an event passes a large answer that
// started before it, and the events keep their order.
#[tokio::test]
async fn a_large_answer_does_not_hold_up_the_events() {
    for fits in [false, true] {
        let (near, far) = tokio::io::duplex(1024);
        let (from_near, to_far) = tokio::io::split(near);
        let (from_far, to_near) = tokio::io::split(far);
        let (outbox, back) = (Outbox::default(), Outbox::default());
        if fits {
            outbox.fits();
            back.fits();
        }
        let large: Vec<u8> = (0..1_000_000u32).map(|n| n as u8).collect();
        let event =
            |name: &str| Message::Event { name: name.to_string(), project: None, number: 0 };
        outbox.send(answer("large"), large.clone());
        for name in ["a", "b", "c"] {
            outbox.send(event(name), name.as_bytes().to_vec());
        }
        let (writes, hears) = (outbox.clone(), outbox.clone());
        let written = tokio::spawn(async move { writes.write_to(to_far).await });
        tokio::spawn(async move { Inbox::new(from_near, hears).receive().await });
        let acknowledges = back.clone();
        tokio::spawn(async move { acknowledges.write_to(to_near).await });

        let mut inbox = Inbox::new(from_far, back.clone());
        inbox.trust();
        for name in ["a", "b", "c"] {
            assert_eq!(inbox.receive().await.unwrap(), (event(name), name.as_bytes().to_vec()));
        }
        let (message, body) = inbox.receive().await.unwrap();
        assert_eq!(message, answer("large"));
        assert!(body == large, "the answer is whole");
        outbox.close();
        assert!(!outbox.send(Message::ping(), Vec::new()), "a closed outbox takes nothing");
        written.await.unwrap().unwrap();
        assert!(inbox.receive().await.is_err(), "the stream ended");
    }
}

fn part(number: u32, count: usize) -> Vec<u8> {
    let head = [&[0u8][..], &number.to_be_bytes(), &(count as u32).to_be_bytes()].concat();
    [head, vec![0; count]].concat()
}

fn frame(flags: u8, bytes: &[u8]) -> Vec<u8> {
    let count = (bytes.len() as u32).to_be_bytes();
    [&[flags, 0, 0, 0, 1][..], &count, bytes].concat()
}

// RNC-FR-HELO, RNC-FR-STRM, RNC-FR-ZCFM: a side that did not say who it is cannot
// fill the memory of the other one, in one message, in many, or in one that grows.
// Bytes that are no message end the connection.
#[tokio::test]
async fn bytes_that_are_too_many_or_no_message_are_refused() {
    let grows = pack::Packer::new().unwrap().pack(&vec![0u8; PART + 1]).unwrap();
    let unknown = br#"{"t":"run_this"}"#;
    let head = (unknown.len() as u32).to_be_bytes();
    for (bytes, why) in [
        ([part(1, PART), part(1, 1)].concat(), "a message is too large"),
        ([part(1, PART / 2), part(2, PART / 2), part(3, 1)].concat(), "a message is too large"),
        (part(1, 0), "a part is empty"),
        (part(1, PART + 1), "a part is too large"),
        (frame(LAST | PACKED, &grows), "a part is packed too early"),
        (frame(LAST, &[0, 0, 0, 9]), "a message has no head"),
        (frame(LAST, &[&head[..], unknown].concat()), "a message is not known"),
    ] {
        let error = Inbox::new(&bytes[..], Outbox::default()).receive().await.unwrap_err();
        assert_eq!((error.kind(), error.to_string().as_str()), (io::ErrorKind::InvalidData, why));
    }
    let bytes = frame(LAST | PACKED, &grows);
    let mut trusts = Inbox::new(&bytes[..], Outbox::default());
    trusts.trust();
    assert_eq!(trusts.receive().await.unwrap_err().to_string(), "a part is too large");
}

// RNC-FR-JQOW: the messages of a build with no rules for slow networks, as it wrote
// them, are read, and that build finds in ours what it needs. Each message has the
// flag of the last part and no other.
#[tokio::test]
async fn an_earlier_build_can_be_asked_and_ended() {
    for text in [
        r#"{"t":"ping"}"#,
        r#"{"t":"pong"}"#,
        r#"{"t":"hello","protocol":1,"build":"b","buildTime":5,"laptop":{"id":"l","name":"L"},"nonce":"n"}"#,
        r#"{"t":"request","id":"1","window":"w","cmd":"environment_status","raw":false,"headers":[]}"#,
        r#"{"t":"welcome","host":{"environment":"e"},"proof":{"certificate":"c","signature":"s"}}"#,
        r#"{"t":"answer","id":"1","ok":true,"raw":false}"#,
    ] {
        let message: Message = serde_json::from_str(text).unwrap();
        let theirs: serde_json::Value = serde_json::from_str(text).unwrap();
        let ours = serde_json::to_value(&message).unwrap();
        for (name, value) in theirs.as_object().unwrap() {
            if value.is_object() {
                continue;
            }
            assert_eq!(&ours[name], value, "{name} of {text}");
        }
        let outbox = Outbox::default();
        outbox.send(message, vec![b'x'; 5_000]);
        outbox.close();
        let mut bytes = Vec::new();
        outbox.write_to(&mut bytes).await.unwrap();
        assert_eq!(bytes[0], LAST, "{text}");
        assert!(bytes.ends_with(&[b'x'; 5_000]), "{text}");
    }
}

// RNC-FR-ZCFM: what can hold a secret goes out as it is, and other text gets
// smaller.
#[tokio::test]
async fn a_secret_does_not_enter_the_compressed_stream() {
    let request = Message::Request {
        id: "1".to_string(),
        window: "w".to_string(),
        cmd: "save_compute_provider".to_string(),
        raw: false,
        headers: Vec::new(),
        has: None,
        base: None,
    };
    let channel = Message::Channel { window: "w".to_string(), channel: 1, raw: true };
    let body = b"token-1234 ".repeat(200);
    for (message, body, is_plain) in [
        (request, body.clone(), true),
        (Message::Unlock { key: "k".repeat(2_000) }, Vec::new(), true),
        (Message::VaultKey { key: "k".repeat(2_000) }, Vec::new(), true),
        (Message::Rest { id: "1".to_string(), from: 5 }, body.clone(), true),
        (Message::Pair { secret: "s".repeat(2_000), laptop: Laptop::default() }, Vec::new(), true),
        (channel, body, false),
    ] {
        let outbox = Outbox::default();
        outbox.fits();
        outbox.send(message.clone(), body.clone());
        outbox.close();
        let mut bytes = Vec::new();
        outbox.write_to(&mut bytes).await.unwrap();
        assert_eq!(bytes[0] & PACKED == 0, is_plain, "{message:?}");
        assert_eq!(bytes.len() > 2_000, is_plain, "{message:?}");
        let mut inbox = Inbox::new(&bytes[..], Outbox::default());
        inbox.trust();
        assert_eq!(inbox.receive().await.unwrap(), (message, body));
    }
}

// RNC-FR-GVSU: of the events that wait, an equal one goes only where no other state
// is after it. So the last state always arrives.
#[tokio::test]
async fn the_last_state_arrives() {
    for (name, states, expected) in [
        ("mcp-server-status-changed", "aab", "ab"),
        ("mcp-server-status-changed", "aba", "aba"),
        ("git-output-line", "aab", "aab"),
    ] {
        let outbox = Outbox::default();
        for state in states.bytes() {
            let event = Message::Event { name: name.to_string(), project: None, number: 0 };
            outbox.send(event, vec![state]);
        }
        outbox.close();
        let mut bytes = Vec::new();
        outbox.write_to(&mut bytes).await.unwrap();
        let mut inbox = Inbox::new(&bytes[..], Outbox::default());
        let mut arrived = String::new();
        while let Ok((_, body)) = inbox.receive().await {
            arrived += &String::from_utf8(body).unwrap();
        }
        assert_eq!(arrived, expected, "{name} {states}");
    }
}
