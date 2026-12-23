//! The request gate of GitHub (`GTC-git.md` GTC-FR-YESM to GTC-FR-HZXW), and
//! each client behind it against a local server.

use super::*;
use crate::http::tests::{json_reply, reply, Loopback};

const SECRET: &str = "secret-token";
const NOW: u64 = 1_700_000_000;

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

// GTC-FR-SQEX, GTC-FR-ZYFG, GTC-FR-TPOZ: which answers are limit answers, the
// wait that each one names, and whether a spent window caused it.
#[test]
fn a_limit_answer_is_known_from_its_status_headers_and_body() {
    let limit = |named: Option<u64>, spent| Some(Limit { named: named.map(secs), spent });
    let secondary = r#"{"message":"You have exceeded a secondary rate limit"}"#;
    let spent = |reset| vec![("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", reset)];
    let after = vec![("retry-after", "7")];
    for (name, status, headers, body, expected) in [
        ("429", 429, vec![], "", limit(None, false)),
        ("429 with a wait", 429, after.clone(), "", limit(Some(7), false)),
        ("403 with a wait", 403, after.clone(), "", limit(Some(7), false)),
        ("403 secondary", 403, vec![], secondary, limit(None, false)),
        ("403 spent", 403, spent("1700000030"), "", limit(Some(30), true)),
        ("a reset that is past", 403, spent("1699999999"), "", limit(None, true)),
        ("a reset too far away", 403, spent("1800000000"), "", limit(Some(3600), true)),
        (
            "a wait and a spent window",
            429,
            [after, spent("1700000030")].concat(),
            "",
            limit(Some(7), false),
        ),
        ("a wait that is no number", 403, vec![("retry-after", "soon")], "", limit(None, false)),
        ("a wait of 0", 429, vec![("retry-after", "0")], "", limit(None, false)),
        (
            "a wait too long",
            429,
            vec![("retry-after", "18446744073709551615")],
            "",
            limit(Some(86_400), false),
        ),
        ("403 refused", 403, vec![("x-ratelimit-remaining", "12")], "{}", None),
        ("401", 401, spent("1700000030"), "", None),
        ("404", 404, vec![], secondary, None),
        ("503 with a wait", 503, vec![("retry-after", "7")], "", None),
    ] {
        let header = |wanted: &str| headers.iter().find(|(n, _)| *n == wanted).map(|(_, v)| *v);
        assert_eq!(limit_of(status, header, body, NOW), expected, "{name}");
    }
}

// GTC-FR-ZYFG, GTC-FR-MIGL, GTC-FR-TPOZ: how long a hold is, what it stops, and
// what ends the count.
#[test]
fn a_hold_stops_its_requests_until_its_end() {
    let gate = Gate::default();
    let key = ("api.github.com".to_string(), 1);
    let unnamed = Limit { named: None, spent: false };
    let mut now = NOW * 1000;

    for wait in [60, 120, 240, 480, 960, 1920, 3600, 3600] {
        gate.limited(&key, Lane::Rest, unnamed, now);
        let end = now + wait * 1000;
        for lane in [Lane::Rest, Lane::Search, Lane::Graphql] {
            assert_eq!(gate.held(&key, lane, end - 1), Some(end), "{wait}");
        }
        assert_eq!(gate.held(&key, Lane::Rest, end), None, "{wait}: over");
        now = end;
    }
    let other = ("api.github.com".to_string(), 2);
    gate.limited(&key, Lane::Rest, unnamed, now);
    assert_eq!(gate.held(&other, Lane::Rest, now), None, "another credential");
    now += 3_600_000;

    gate.succeeded(&key, Lane::Rest, None, now);
    let again = gate.limited(&key, Lane::Rest, unnamed, now);
    assert_eq!(again.until, now + 60_000, "a success ends the count");
    now = again.until;

    gate.succeeded(&key, Lane::Search, Some(secs(30)), now);
    assert_eq!(gate.held(&key, Lane::Search, now), Some(now + 30_000));
    assert_eq!(gate.held(&key, Lane::Rest, now), None, "a spent window stops its own lane");
    let spent = Limit { named: Some(secs(30)), spent: true };
    gate.limited(&key, Lane::Graphql, spent, now);
    assert_eq!(gate.held(&key, Lane::Graphql, now), Some(now + 30_000));
    assert_eq!(gate.held(&key, Lane::Rest, now), None, "also after a limit answer");

    // Requests that were on their way when the hold started are no further
    // answers, and a shorter hold does not cut a longer one.
    let burst = ("api.github.com".to_string(), 3);
    for _ in 0..4 {
        assert_eq!(gate.limited(&burst, Lane::Rest, unnamed, now).until, now + 60_000);
    }
    let short = Limit { named: Some(secs(5)), spent: false };
    assert_eq!(gate.limited(&burst, Lane::Rest, short, now).until, now + 60_000);
}

// GTC-FR-TPOZ
#[test]
fn a_path_names_the_requests_that_share_a_limit() {
    for (path, lane) in [
        ("/repos/acme/app/pulls/1", Lane::Rest),
        ("/api/v3/repos/acme/search/pulls", Lane::Rest),
        ("/search/issues", Lane::Search),
        ("/api/v3/search/issues", Lane::Search),
        ("/graphql", Lane::Graphql),
        ("/api/graphql", Lane::Graphql),
    ] {
        assert_eq!(Lane::of(path), lane, "{path}");
    }
}

// GTC-FR-HZXW
#[test]
fn a_limit_error_carries_its_time_and_reads_in_words() {
    assert_eq!(limited_wire(NOW), "github_rate_limited: 2023-11-14T22:13:20Z");
    assert_eq!(limited_text("github_rate_limited_twice"), None);
    let soon = limited_text(&limited_wire(now_ms() / 1000 + 600)).expect("words");
    assert!(soon.contains("in 10 minutes") || soon.contains("in 9 minutes"), "{soon}");
    assert!(limited_words(Some(5)).ends_with("Try again in 1 minute."));
    assert!(limited_text(ERR_RATE_LIMITED).is_some_and(|text| text.ends_with("later.")));
}

/// One call of a client against the local server at `base`, with the error it
/// gives.
type Call = fn(&str) -> String;

/// Every client of GitHub, by name.
fn clients() -> Vec<(&'static str, Call)> {
    use crate::git::pull_requests::client::{
        get_at, write_at, GithubPullRequests, HostedGithubPullRequests, WriteMethod,
    };
    use crate::github_polling::client::{GithubProjects, HttpGithubProjects};
    use crate::github_publication::client::{GithubIssues, HttpGithubIssues};
    use crate::graduation::proof::publish::{HttpPages, PagesApi, PagesRepository};
    vec![
        ("pull request read", |base| format!("{:?}", get_at(base, SECRET, "/user").unwrap_err())),
        ("pull request text", |base| {
            let client = HostedGithubPullRequests::at(base, base);
            format!("{:?}", client.get_text(SECRET, "/user").unwrap_err())
        }),
        ("pull request write", |base| {
            let sent = write_at(base, WriteMethod::Post, SECRET, "/x", &serde_json::json!({}));
            format!("{:?}", sent.unwrap_err())
        }),
        ("polling", |base| {
            let client = HttpGithubProjects::at(&format!("{base}/graphql"));
            client.viewer_projects(SECRET).unwrap_err()
        }),
        ("publication read", |base| {
            HttpGithubIssues::at(base).get_issue(SECRET, "acme", "app", 1).unwrap_err()
        }),
        ("publication check", |base| {
            format!("{:?}", HttpGithubIssues::at(base).probe(SECRET, "acme", "app"))
        }),
        ("token check", |base| {
            let checked = crate::github_tokens::verify_at(&format!("{base}/user"), SECRET);
            format!("{:?}", checked.unwrap_err())
        }),
        ("app", |base| {
            // Each request of an App has a new JWT, with the App as its issuer.
            static ISSUED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let at = ISSUED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            format!("{:?}", crate::github_apps::app_facts_at(base, 42, at).unwrap_err())
        }),
        ("delivery plan", |base| {
            crate::delivery::github::http::tests::read_at(base, SECRET).unwrap_err()
        }),
        ("proof pages", |base| {
            let target =
                PagesRepository { host: String::new(), owner: "acme".into(), repo: "app".into() };
            HttpPages::at(base).source(SECRET, &target).unwrap_err()
        }),
    ]
}

/// Whether the text of an error, in any of its shapes, is a limit.
fn says_limited(error: &str) -> bool {
    ["RateLimited(", "Limited(", ERR_RATE_LIMITED].iter().any(|word| error.contains(word))
}

// GTC-FR-YESM, GTC-FR-SQEX, GTC-FR-HZXW, GTS-FR-UZKP, GAC-FR-TIIW, GPP-FR-SUFH,
// GHP-FR-PVOA, GDP-FR-MHKY: every client reads a limit answer as a limit and not
// as a refused token, and sends nothing before its end.
#[test]
fn no_client_sends_while_github_limits_the_credential() {
    // Every server stands before the first call, so each has a port of its own.
    let limited = || reply(403, &[("retry-after", "3000")], b"{}");
    let served = clients().into_iter().map(|client| (client, Loopback::serve(vec![limited()])));
    for ((name, call), server) in served.collect::<Vec<_>>() {
        let base = server.url("");

        for attempt in ["the limit answer", "the held request"] {
            let error = call(&base);
            assert!(says_limited(&error), "{name}, {attempt}: {error}");
        }

        assert_eq!(server.requests().len(), 1, "{name}: the second request is not sent");
    }
    // GTC-FR-GOZL: each hold is one record, with no credential.
    let records = BUFFER.query(&Default::default(), None, 5000).expect("the log").records;
    let holds: Vec<_> =
        records.iter().filter(|r| r.message.contains("requests are held")).collect();
    assert_eq!(holds.len(), clients().len());
    let fields = &holds[0].fields;
    assert_eq!((&fields["cause"], &fields["status"]), (&"limit_answer".into(), &403.into()));
    assert!(fields["host"].as_str().is_some_and(|host| host.starts_with("127.0.0.1:")));
    assert!(fields["until"].as_str().is_some_and(|until| until.ends_with('Z')));
    assert!(!format!("{holds:?}").contains(SECRET));
}

// GTC-FR-SQEX, GTC-FR-MIGL: a GraphQL answer 200 can be a limit answer, and a
// success that spends the window holds the next request.
#[test]
fn an_answer_200_can_start_a_hold() {
    use crate::github_polling::client::{GithubProjects, HttpGithubProjects};
    let body = r#"{"errors":[{"type":"RATE_LIMITED"}]}"#;
    let server = Loopback::serve(vec![json_reply(200, body)]);
    let client = HttpGithubProjects::at(&server.url("/graphql"));
    for _ in 0..2 {
        assert!(says_limited(&client.viewer_projects(SECRET).unwrap_err()));
    }
    assert_eq!(server.requests().len(), 1);

    let reset = (now_ms() / 1000 + 600).to_string();
    let spent = [("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", reset.as_str())];
    let server = Loopback::serve(vec![reply(200, &spent, b"{}")]);
    let read = || {
        crate::git::pull_requests::client::get_at(&server.url(""), "other", "/repos/acme/app/pulls")
    };
    assert!(read().is_ok(), "the answer itself is a success");
    assert!(says_limited(&format!("{:?}", read().unwrap_err())));
    assert_eq!(server.requests().len(), 1);
}

/// The source files below `folder`, tests left out.
fn sources(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("a folder").flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() && name != "tests" {
            sources(&path, found);
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            found.push(path);
        }
    }
}

// GTC-FR-YESM: a file that builds a request to GitHub sends it through the gate.
#[test]
fn every_module_that_talks_to_github_uses_the_gate() {
    let mut files = Vec::new();
    sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let mut senders = 0;
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a source file");
        // The media type of the API is on every request to it.
        if !text.contains("application/vnd.github") {
            continue;
        }
        senders += 1;
        assert!(text.contains("github_gate::"), "{} does not use the gate", file.display());
        assert!(!text.contains(".send()"), "{} sends past the gate", file.display());
    }
    assert!(senders >= 7, "the search found {senders} files");
}
