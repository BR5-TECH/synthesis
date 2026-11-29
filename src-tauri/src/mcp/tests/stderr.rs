//! The reader of standard error of a `stdio` server (MCS-FR-ROVQ,
//! MCS-FR-TNYA), against in-memory streams and a real process.

use std::pin::Pin;
use std::task::{Context, Poll};

use super::*;
use crate::mcp::connect::{
    drain_stderr, read_stderr, RealConnector, StderrTail, STDERR_LINE_BYTES,
};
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

/// A stream that gives one byte on each read, and then its end.
struct OneByteAtATime(Vec<u8>, usize);

impl tokio::io::AsyncRead for OneByteAtATime {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let at = self.1;
        if let Some(byte) = self.0.get(at).copied() {
            buf.put_slice(&[byte]);
            self.1 += 1;
        }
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

// MCS-FR-ROVQ: a read error of standard error gives one WARN record that names
// the server and the kind of the error and holds no line of the stream, and
// the tail is closed.
#[tokio::test]
async fn a_read_error_is_recorded_without_the_stream_and_closes_the_tail() {
    let tail = StderrTail::default();
    let observer = RecordingObserver::default();
    let secret = "sk-secret-0123456789abcdef".to_string();
    let stream = FailsAfter(format!("kept {secret}\n").into_bytes());
    drain_stderr(stream, &tail, std::slice::from_ref(&secret), &observer, "leaky").await;
    assert!(tail.is_closed(), "the tail is closed after the error");
    assert_eq!(tail.lines(), vec!["kept sk-s…cdef"]);
    {
        let logs = observer.logs.lock().unwrap();
        assert_eq!(logs.len(), 1, "one record");
        let (level, message, fields) = &logs[0];
        assert_eq!(*level, LogLevel::Warn);
        assert_eq!(message, "mcp server standard error could not be read");
        assert_eq!(fields.get("server").and_then(|v| v.as_str()), Some("leaky"));
        assert_eq!(fields.get("errorKind").and_then(|v| v.as_str()), Some("BrokenPipe"));
    }
    let text = observer.log_text();
    assert!(!text.contains("kept"), "no line of the stream: {text}");
    assert!(!text.contains("0123456789"), "no part of the secret: {text}");
}

// MCS-FR-ROVQ: a stream that ends closes the tail and records nothing.
#[tokio::test]
async fn a_stream_that_ends_closes_the_tail_and_records_nothing() {
    let tail = StderrTail::default();
    let observer = RecordingObserver::default();
    drain_stderr(b"one\n".as_slice(), &tail, &[], &observer, "quiet").await;
    assert!(tail.is_closed());
    assert_eq!(tail.lines(), vec!["one"]);
    assert!(observer.logs.lock().unwrap().is_empty());
}

// MCS-FR-ROVQ, MCS-FR-TNYA: a stream that gives one byte on each read gives
// the same masked, lossy lines as one that gives all of them at once.
#[tokio::test]
async fn a_stream_read_one_byte_at_a_time_gives_the_same_lines() {
    let secret = "sk-live-0123456789abcdef".to_string();
    let mut stream = format!("head {secret} tail ").into_bytes();
    stream.extend_from_slice(b"\xff end\r\nnext\n");
    let whole = StderrTail::default();
    read_stderr(stream.as_slice(), &whole, std::slice::from_ref(&secret)).await.expect("read");
    let bytewise = StderrTail::default();
    read_stderr(OneByteAtATime(stream, 0), &bytewise, std::slice::from_ref(&secret))
        .await
        .expect("read");
    assert_eq!(whole.lines(), vec!["head sk-l…cdef tail \u{fffd} end", "next"]);
    assert_eq!(bytewise.lines(), whole.lines());
}

// MCS-FR-TNYA: an empty secret value masks nothing, and the read goes on.
#[tokio::test]
async fn an_empty_secret_value_masks_nothing() {
    let tail = StderrTail::default();
    read_stderr(b"a line\nanother\n".as_slice(), &tail, &[String::new()]).await.expect("read");
    assert_eq!(tail.lines(), vec!["a line", "another"]);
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
