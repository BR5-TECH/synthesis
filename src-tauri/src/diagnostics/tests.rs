use super::*;
use crate::terminals::tmux::NoTmux;

// DGC-FR-TFLX: a path under the home folder starts with `~`; a value with
// another character, or a longer one, is `redacted`.
#[test]
fn the_redaction() {
    let home = Some("/Users/someone");
    assert_eq!(redact_with("/Users/someone/bin/tmux", home), "~/bin/tmux");
    assert_eq!(redact_with("/Users/someone", home), "~");
    assert_eq!(redact_with("/Users/someone/bin/tmux", Some("/Users/someone/")), "~/bin/tmux");
    assert_eq!(redact_with("/bin/tmux", Some("/")), "/bin/tmux");
    assert_eq!(redact_with("/Users/someoneelse/x", home), "/Users/someoneelse/x");
    assert_eq!(redact_with("/opt/homebrew/bin/tmux", home), "/opt/homebrew/bin/tmux");
    for kept in
        ["requires_approval", "tmux 3.5a", "08:49:29 terminal tmux call failed", "aarch64", "0.1.0"]
    {
        assert_eq!(redact_with(kept, home), kept);
    }
    for refused in [
        "https://example.com/x",
        "token=abc",
        "ghp_x@y",
        "it failed: \"no such file\"",
        "line\nbreak",
        "naïve",
        &"a".repeat(121),
    ] {
        assert_eq!(redact_with(refused, home), "redacted", "{refused}");
    }
    assert_eq!(redact_with(&"a".repeat(120), home), "a".repeat(120));
}

// DGC-FR-TFLX: a row redacts its value when it is made.
#[test]
fn a_row_redacts_its_value() {
    let item = DiagnosticItem::new("Version", "https://x.y", Status::Info);
    assert_eq!(item.value, "redacted");
    let json = serde_json::to_value(&item).unwrap();
    assert_eq!(json["status"], "info");
    assert_eq!(json["label"], "Version");
}

fn context() -> Context {
    Context { tmux: Arc::new(NoTmux), agent: None }
}

fn ok_rows(_: &Context) -> Vec<DiagnosticItem> {
    vec![DiagnosticItem::new("a", "b", Status::Ok)]
}

fn panics(_: &Context) -> Vec<DiagnosticItem> {
    panic!("a provider that fails");
}

fn blocks(_: &Context) -> Vec<DiagnosticItem> {
    // Never answers: the run must give up on it at its limit.
    let (_tx, rx) = std::sync::mpsc::channel::<()>();
    let _ = rx.recv();
    Vec::new()
}

// DGC-FR-FMJG, DGC-FR-VDFD: a provider that fails gives one fail row, the
// others still return, and the order of the list holds. The limit is long, so
// the result does not depend on the speed of the machine.
#[test]
fn a_failed_provider_gives_a_fail_row() {
    let providers = [
        Provider { id: "one", title: "One", rows: ok_rows },
        Provider { id: "two", title: "Two", rows: panics },
        Provider { id: "three", title: "Three", rows: ok_rows },
    ];
    let mut failed = Vec::new();
    let sections =
        run_providers(&providers, &context(), Duration::from_secs(60), &mut |id, cause| {
            failed.push((id, cause))
        });
    let ids: Vec<_> = sections.iter().map(|s| s.id).collect();
    assert_eq!(ids, ["one", "two", "three"]);
    assert_eq!(sections[0].items, ok_rows(&context()));
    assert_eq!(
        sections[1].items,
        vec![DiagnosticItem::new("check", "provider_failed", Status::Fail)]
    );
    assert_eq!(sections[2].items, ok_rows(&context()));
    assert_eq!(failed, [("two", "provider_failed")]);
}

// DGC-FR-FMJG: a provider that never answers gives one fail row at its limit.
// The provider blocks for good, so the result does not depend on speed.
#[test]
fn a_provider_past_its_limit_gives_a_fail_row() {
    let providers = [Provider { id: "slow", title: "Slow", rows: blocks }];
    let mut failed = Vec::new();
    let sections =
        run_providers(&providers, &context(), Duration::from_millis(300), &mut |id, cause| {
            failed.push((id, cause))
        });
    assert_eq!(
        sections[0].items,
        vec![DiagnosticItem::new("check", "provider_timeout", Status::Fail)]
    );
    assert_eq!(failed, [("slow", "provider_timeout")]);
    assert_eq!(PROVIDER_LIMIT, Duration::from_secs(5));
}

// DGC-FR-HBBI: a run emits one INFO record with the number of sections and
// the time it took, and one WARN record with the section id for each provider
// that failed or ran past its limit. No record holds a value.
#[test]
fn a_run_is_logged_with_no_value() {
    let sink = crate::logging::Unpublished;
    let sections = commands::run_logged(&sink, &context(), Duration::ZERO);
    let records = crate::logging::BUFFER
        .query(&crate::logging::LogFilter::default(), None, 10_000)
        .unwrap()
        .records;
    let runs: Vec<_> = records.iter().filter(|r| r.message == "diagnostics run").collect();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].level, crate::logging::LogLevel::Info);
    assert_eq!(runs[0].fields.get("sections").and_then(|v| v.as_u64()), Some(3));
    assert!(runs[0].fields.contains_key("duration_ms"));
    let warned: Vec<String> = records
        .iter()
        .filter(|r| r.message == "diagnostics check failed")
        .map(|r| {
            assert_eq!(r.level, crate::logging::LogLevel::Warn);
            let keys: Vec<&str> = r.fields.keys().map(String::as_str).collect();
            assert_eq!(keys.len(), 2, "{keys:?}");
            r.fields.get("section").and_then(|v| v.as_str()).unwrap().to_string()
        })
        .collect();
    let failed: Vec<String> = sections
        .iter()
        .filter(|s| s.items.iter().any(|i| i.label == "check" && i.status == Status::Fail))
        .map(|s| s.id.to_string())
        .collect();
    assert_eq!(warned, failed);
}

// DGC-FR-VDFD, DGC-FR-ZBHK, DGC-FR-WQPB: the fixed list gives the
// Application, Terminals, and Logs sections in that order, with the rows of
// each.
#[test]
fn the_fixed_list_of_sections() {
    let sections = run_with(&context(), Duration::from_secs(60), &mut |_, _| {});
    let ids: Vec<_> = sections.iter().map(|s| s.id).collect();
    assert_eq!(ids, ["application", "terminals", "logs"]);
    let labels = |i: usize| sections[i].items.iter().map(|r| r.label).collect::<Vec<_>>();
    assert_eq!(
        labels(0),
        [
            "Version",
            "Operating system",
            "Operating system version",
            "Architecture",
            "Runs from a bundle"
        ]
    );
    assert_eq!(sections[0].items[0].value, env!("CARGO_PKG_VERSION"));
    assert_eq!(sections[0].items[3].value, std::env::consts::ARCH);
    assert_eq!(
        labels(2),
        [
            "Capacity",
            "Records held",
            "Debug records",
            "Info records",
            "Warning records",
            "Error records"
        ]
    );
    assert_eq!(sections[2].items[0].value, crate::logging::BUFFER_CAPACITY.to_string());
}

// DGC-FR-WQPB: the Logs section counts the records of each level.
#[test]
fn the_logs_section_counts_each_level() {
    use crate::logging::{Domain, Unpublished, BUFFER};
    let sink = Unpublished;
    let fields = || crate::log_fields! {};
    crate::logging::log_debug(&sink, &BUFFER, &[Domain::Backend], "d", fields());
    for _ in 0..2 {
        crate::logging::log_info(&sink, &BUFFER, &[Domain::Backend], "i", fields());
    }
    for _ in 0..3 {
        crate::logging::log_warn(&sink, &BUFFER, &[Domain::Backend], "w", fields());
    }
    crate::logging::log_error(&sink, &BUFFER, &[Domain::Backend], "e", fields());
    let rows = logs::rows(&context());
    let value = |label: &str| rows.iter().find(|r| r.label == label).unwrap().value.clone();
    assert_eq!(value("Records held"), "7");
    assert_eq!(value("Debug records"), "1");
    assert_eq!(value("Info records"), "2");
    assert_eq!(value("Warning records"), "3");
    assert_eq!(value("Error records"), "1");
}
