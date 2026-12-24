//! An HTTP server on this computer that takes the place of the API of a vendor.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

/// One recorded call.
#[derive(Clone, Debug)]
pub(super) struct Seen {
    /// The method and the target.
    pub(super) line: String,
    /// By their lower-case names.
    pub(super) headers: BTreeMap<String, String>,
    pub(super) body: String,
}

/// Serve each call with the status and the body that `answer` gives. With the
/// status 0 the connection closes with no answer.
pub(super) fn serve(
    mut answer: impl FnMut(&Seen) -> (u16, String) + Send + 'static,
) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let calls = Arc::new(Mutex::new(Vec::new()));
    let record = calls.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut headers = BTreeMap::new();
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                let Some((name, value)) = header.trim().split_once(':') else { break };
                headers.insert(name.to_ascii_lowercase(), value.trim().to_string());
            }
            let length = headers.get("content-length").map_or(0, |text| text.parse().unwrap());
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let seen = Seen {
                line: line.trim().trim_end_matches(" HTTP/1.1").to_string(),
                headers,
                body: String::from_utf8(body).unwrap(),
            };
            record.lock().unwrap().push(seen.clone());
            let (status, reply) = answer(&seen);
            if status == 0 {
                continue;
            }
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    (base, calls)
}
