//! The reader of standard error of a `stdio` server (MCS-FR-ROVQ,
//! MCS-FR-TNYA), against in-memory streams and a real process.

use std::pin::Pin;
use std::task::{Context, Poll};

use super::*;
use crate::mcp::connect::{read_stderr, RealConnector, StderrTail, STDERR_LINE_BYTES};
use crate::mcp::operations::{run_test, TestPlan};
use crate::mcp::secrets::McpSecrets;
use crate::mcp::status::McpTestResult;

/// A stream that gives its bytes and then a read error.
struct FailsAfter(Vec<u8>);

impl tokio::io::AsyncRead for FailsAfter {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        if self.0.is_empty() {
            return Poll::Ready(Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe)));
        }
        let bytes = std::mem::take(&mut self.0);
        buf.put_slice(&bytes);
        Poll::Ready(Ok(()))
    }
}

// MCS-FR-ROVQ: a byte that is not UTF-8 is replaced and the read goes on to
// the end of the stream, a last line with no line break is kept, and a `\r`
// before the line break is not part of the line.
#[tokio::test]
async fn bytes_that_are_not_utf8_do_not_stop_the_read() {
    let tail = StderrTail::default();
    let stream: &[u8] = b"first\n\xff\xfe broken\r\nafter\nlast without break";
    read_stderr(stream, &tail, &[]).await.expect("read to the end");
    assert_eq!(
        tail.lines(),
        vec!["first", "\u{fffd}\u{fffd} broken", "after", "last without break"],
    );
}

// MCS-FR-ROVQ: an over-long line keeps its first 4 KiB and drops the rest, and
// the next line is read as usual.
#[tokio::test]
async fn an_over_long_line_keeps_its_head() {
    let tail = StderrTail::default();
    let mut stream = "a".repeat(STDERR_LINE_BYTES * 50).into_bytes();
    stream.extend_from_slice(b"\rprogress\rprogress\nnext\n");
    read_stderr(stream.as_slice(), &tail, &[]).await.expect("read to the end");
    let lines = tail.lines();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], "a".repeat(STDERR_LINE_BYTES));
    assert_eq!(lines[1], "next");
}

// MCS-FR-ROVQ: a cut never ends inside a character.
#[tokio::test]
async fn a_cut_ends_on_a_character_boundary() {
    let tail = StderrTail::default();
    let mut stream = "a".repeat(STDERR_LINE_BYTES - 1).into_bytes();
    stream.extend_from_slice("é and more".as_bytes());
    read_stderr(stream.as_slice(), &tail, &[]).await.expect("read to the end");
    assert_eq!(tail.lines(), vec!["a".repeat(STDERR_LINE_BYTES - 1)]);
}

// MCS-FR-ROVQ: a read error ends the read with the error, and the lines before
// it are kept.
#[tokio::test]
async fn a_read_error_stops_the_read_and_is_returned() {
    let tail = StderrTail::default();
    let error = read_stderr(FailsAfter(b"kept\n".to_vec()), &tail, &[]).await.unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
    assert_eq!(tail.lines(), vec!["kept"]);
}

// MCS-FR-TNYA: a secret value is masked in a kept line, also where it stands
// across the 4 KiB cut, so no part of it after the masked form is kept.
#[tokio::test]
async fn secret_values_are_masked_in_kept_lines() {
    let tail = StderrTail::default();
    let secret = "sk-live-0123456789abcdef".to_string();
    let mut long = "b".repeat(STDERR_LINE_BYTES - 6);
    long.push_str(&secret);
    let stream = format!("token={secret}\n{long}\n");
    read_stderr(stream.as_bytes(), &tail, std::slice::from_ref(&secret)).await.expect("read");
    let lines = tail.lines();
    assert_eq!(lines[0], "token=sk-l…cdef");
    assert!(!lines[1].contains("0123456789"), "no part of the secret is kept");
    assert!(lines[1].starts_with(&"b".repeat(STDERR_LINE_BYTES - 6)));
    assert!(lines.iter().all(|line| !line.contains(&secret)));
}

// MCS-FR-TNYA: masked secrets before the cut make the line shorter, and a
// later secret across the cut still leaves no part of itself in the line.
#[tokio::test]
async fn a_secret_across_the_cut_after_masked_secrets_leaves_no_part() {
    let tail = StderrTail::default();
    let secret = "sk-live-0123456789abcdefghijklmnopqrstuv".to_string();
    let mut long = format!("{secret} {secret} ");
    long.push_str(&"b".repeat(STDERR_LINE_BYTES + 4 - long.len()));
    long.push_str(&secret);
    let stream = format!("{long}\n");
    read_stderr(stream.as_bytes(), &tail, std::slice::from_ref(&secret)).await.expect("read");
    let line = &tail.lines()[0];
    assert!(!line.contains("0123456789"), "no part of a secret is kept: {line}");
    assert!(line.starts_with("sk-l…stuv sk-l…stuv b"));
    assert!(line.len() <= STDERR_LINE_BYTES);
}

// MCS-FR-TNYA: a secret that starts before the cut and ends after it is kept
// whole, so it is masked.
#[tokio::test]
async fn a_secret_that_starts_before_the_cut_is_masked_whole() {
    let tail = StderrTail::default();
    let secret = "sk-live-0123456789abcdefghijklmnopqrstuv".to_string();
    let mut long = "b".repeat(STDERR_LINE_BYTES - 10);
    long.push_str(&secret);
    long.push_str(&"c".repeat(100));
    let stream = format!("{long}\n");
    read_stderr(stream.as_bytes(), &tail, std::slice::from_ref(&secret)).await.expect("read");
    let line = &tail.lines()[0];
    assert!(line.ends_with("sk-l…stuv"), "the secret is kept whole and masked");
    assert!(!line.contains('c'));
}

// MCS-FR-TNYA, MCS-FR-ERQP: a failed test of a real server that writes its
// secret variable to standard error shows the masked form alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_test_masks_the_secret_of_the_server() {
    let dir = tempfile::TempDir::new().unwrap();
    let secrets = Arc::new(MemoryMcpSecrets::default());
    secrets.set(&"/repo".into(), "leaky", "env:SECRET", "sk-live-0123456789abcdef").unwrap();
    let manager = McpManager::new(secrets, Arc::new(RealConnector), fast_timing());
    let python = if cfg!(windows) { "python" } else { "python3" };
    let server = McpServer {
        id: "leaky".to_string(),
        name: "Leaky".to_string(),
        enabled: true,
        disabled_tools: Vec::new(),
        transport: McpTransport::Stdio(StdioTransport {
            command: python.to_string(),
            args: vec![
                "-c".into(),
                "import os, sys\nsys.stderr.write('key ' + os.environ['SECRET'] + '\\n')\nsys.exit(3)"
                    .into(),
            ],
            secret_env: vec!["SECRET".to_string()],
            ..Default::default()
        }),
    };
    let plan = TestPlan::Run {
        owner: "/repo".into(),
        root: dir.path().to_path_buf(),
        record: Box::new(server),
    };
    let McpTestResult::Refused { stderr_tail, .. } = run_test(&manager, plan).await else {
        panic!("refused")
    };
    assert_eq!(stderr_tail, vec!["key sk-l…cdef"]);
}
