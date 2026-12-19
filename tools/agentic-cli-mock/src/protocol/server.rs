//! The frame of the server modes (ACM-FR-TKDQ, ACM-FR-UOIL).
//!
//! A server mode binds `127.0.0.1` at a port that the system assigns, writes
//! `listening <address>` as one line to stdout, and serves on a thread of its
//! own until stdin closes. Then it stops the server, waits for each scenario
//! engine to end, and writes the first failure, if there is one.
//!
//! ACM-FR-06: the only socket is this loopback listener and the connections it
//! accepts. No hostname is resolved, because the address is a literal.

use std::convert::Infallible;
use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr, TcpListener as StdListener};
use std::sync::atomic::AtomicUsize;
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use hyper::body::Incoming;
use hyper::http::HeaderMap;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use serde_json::Value;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

use super::body::Body;
use super::engine::{self, BridgeChannel, Failed};
use super::{a2a, acp_http, acp_ws, Mode, ProtocolScenario};
use crate::diagnostics::{FailureRecord, MismatchType};
use crate::{emit_failure, Environment};

/// What every connection of a server mode shares.
pub struct Shared {
    pub scenario: ProtocolScenario,
    /// The address the listener holds.
    pub address: SocketAddr,
    /// The next ACP prompt script, shared by every connection.
    pub prompts: AtomicUsize,
    /// The first failure. Only the first one is written (ACM-FR-23).
    failure: Mutex<Option<FailureRecord>>,
    /// The threads of the ACP scenario engines.
    engines: Mutex<Vec<JoinHandle<()>>>,
}

/// Lock a mutex. A panic on another thread does not stop the mock.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    /// Keep `record` where it is the first failure of the run.
    pub fn fail(&self, record: FailureRecord) {
        let mut slot = lock(&self.failure);
        if slot.is_none() {
            *slot = Some(record);
        }
    }

    /// True where the scenario has no bearer, or the request carries it.
    pub fn authorized(&self, headers: &HeaderMap) -> bool {
        let Some(bearer) = &self.scenario.bearer else {
            return true;
        };
        let expected = format!("Bearer {bearer}");
        headers.get("authorization").and_then(|v| v.to_str().ok()) == Some(expected.as_str())
    }

    /// The base URL of the mock, for example `http://127.0.0.1:53211`.
    pub fn base_url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Start one ACP scenario engine on a thread of its own. The returned
    /// sender feeds it the client's messages; `output` takes the agent's
    /// messages. The engine ends when every sender is dropped. `failed` runs
    /// once where the engine ends on a failed step, after the engine sent its
    /// last answers, so the transport can end what the client still reads.
    pub fn spawn_engine(
        self: &Arc<Self>,
        output: Box<dyn FnMut(Value) + Send>,
        failed: Box<dyn FnOnce() + Send>,
    ) -> mpsc::Sender<Value> {
        let (sender, input) = mpsc::channel();
        let shared = Arc::clone(self);
        let handle = std::thread::spawn(move || {
            let mut channel = BridgeChannel { input, output };
            if let Err(Failed(index, mismatch)) =
                engine::serve(&shared.scenario, &mut channel, &shared.prompts)
            {
                shared.fail(FailureRecord::protocol_mismatch(index, mismatch));
                failed();
            }
        });
        lock(&self.engines).push(handle);
        sender
    }
}

/// Accept connections until `stopped` fires. `handle` takes each one.
pub async fn accept_until_stopped(
    listener: TcpListener,
    mut stopped: oneshot::Receiver<()>,
    mut handle: impl FnMut(TcpStream),
) {
    loop {
        tokio::select! {
            _ = &mut stopped => return,
            accepted = listener.accept() => {
                if let Ok((stream, _)) = accepted {
                    handle(stream);
                }
            }
        }
    }
}

/// Serve HTTP/1.1 on one connection with `service`.
pub fn serve_http<F, Fut>(stream: TcpStream, service: F)
where
    F: Fn(Request<Incoming>) -> Fut + Send + 'static,
    Fut: Future<Output = Response<Body>> + Send + 'static,
{
    let service = hyper::service::service_fn(move |request| {
        let answer = service(request);
        async move { Ok::<_, Infallible>(answer.await) }
    });
    tokio::spawn(async move {
        let _ = hyper::server::conn::http1::Builder::new()
            .serve_connection(TokioIo::new(stream), service)
            .await;
    });
}

/// ACM-FR-TKDQ: run a server mode until stdin closes. The exit status is 0,
/// or 65 where a step failed or still waits (ACM-FR-UOIL).
pub fn serve(mode: Mode, scenario: ProtocolScenario, env: &mut Environment<'_>) -> u8 {
    let config = |env: &mut Environment<'_>| {
        emit_failure(
            env.stderr,
            FailureRecord::configuration_error(None, MismatchType::ListenFailed),
        )
    };
    let Ok(listener) = StdListener::bind((Ipv4Addr::LOCALHOST, 0)) else {
        return config(env);
    };
    let Ok(address) = listener.local_addr() else {
        return config(env);
    };
    if listener.set_nonblocking(true).is_err() {
        return config(env);
    }
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        return config(env);
    };
    let shared = Arc::new(Shared {
        scenario,
        address,
        prompts: AtomicUsize::new(0),
        failure: Mutex::new(None),
        engines: Mutex::new(Vec::new()),
    });
    let _ = writeln!(env.stdout, "listening {address}");
    let _ = env.stdout.flush();

    let (stop, stopped) = oneshot::channel::<()>();
    let server = {
        let shared = Arc::clone(&shared);
        std::thread::spawn(move || {
            runtime.block_on(async move {
                let Ok(listener) = TcpListener::from_std(listener) else { return };
                match mode {
                    Mode::A2a => a2a::serve(listener, shared, stopped).await,
                    Mode::AcpWebsocket => acp_ws::serve(listener, shared, stopped).await,
                    Mode::AcpHttp => acp_http::serve(listener, shared, stopped).await,
                    Mode::AcpStdio => {}
                }
            });
            // Dropping the runtime drops every connection task, and with them
            // the senders that feed the engines.
            drop(runtime);
        })
    };

    // ACM-FR-TKDQ: serve until stdin closes.
    let _ = std::io::copy(env.stdin, &mut std::io::sink());
    let _ = stop.send(());
    let _ = server.join();
    let engines = std::mem::take(&mut *lock(&shared.engines));
    for engine in engines {
        let _ = engine.join();
    }
    let failure = lock(&shared.failure).take();
    match failure {
        Some(record) => emit_failure(env.stderr, record),
        None => 0,
    }
}
