//! The HTTP bodies of the server modes: a whole body, and two kinds of
//! server-sent event stream.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use bytes::Bytes;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full};
use hyper::body::Frame;
use hyper::{Response, StatusCode};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedReceiver;

use super::server::lock;

pub type Body = BoxBody<Bytes, Infallible>;

/// One server-sent event that holds `message`.
pub fn event(message: &Value) -> Bytes {
    Bytes::from(format!("data: {message}\n\n"))
}

/// A response with no body.
pub fn status(status: StatusCode) -> Response<Body> {
    let mut response = Response::new(Full::new(Bytes::new()).boxed());
    *response.status_mut() = status;
    response
}

/// A `200` response with a JSON body.
pub fn json(value: &Value) -> Response<Body> {
    let mut response = Response::new(Full::new(Bytes::from(value.to_string())).boxed());
    response.headers_mut().insert("content-type", "application/json".parse().expect("header"));
    response
}

/// A `200` response with an event stream body.
pub fn stream(
    body: impl hyper::body::Body<Data = Bytes, Error = Infallible> + Send + Sync + 'static,
) -> Response<Body> {
    let mut response = Response::new(BoxBody::new(body));
    let headers = response.headers_mut();
    headers.insert("content-type", "text/event-stream".parse().expect("header"));
    headers.insert("cache-control", "no-cache".parse().expect("header"));
    response
}

/// An event stream fed by a channel. The stream ends when every sender is
/// dropped.
pub struct ChannelBody(pub UnboundedReceiver<Bytes>);

impl hyper::body::Body for ChannelBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        self.0.poll_recv(cx).map(|chunk| chunk.map(|bytes| Ok(Frame::data(bytes))))
    }
}

/// The messages that wait for an event stream. One reader at a time takes
/// them: a new reader ends the stream of the one before it, so no message
/// goes to a stream that the client has left.
#[derive(Default)]
pub struct Queue {
    items: VecDeque<Value>,
    waker: Option<Waker>,
    generation: u64,
    /// No message comes any more. A reader ends once it took the rest.
    closed: bool,
}

pub type SharedQueue = Arc<Mutex<Queue>>;

impl Queue {
    pub fn push(&mut self, message: Value) {
        self.items.push_back(message);
        if let Some(waker) = self.waker.take() {
            waker.wake();
        }
    }

    /// End the queue: its reader takes the messages that wait, and then its
    /// stream ends.
    pub fn close(&mut self) {
        self.closed = true;
        if let Some(waker) = self.waker.take() {
            waker.wake();
        }
    }

    /// A new reader of `queue`. The reader before it ends.
    pub fn reader(queue: &SharedQueue) -> QueueBody {
        let mut inner = lock(queue);
        inner.generation += 1;
        if let Some(waker) = inner.waker.take() {
            waker.wake();
        }
        QueueBody { queue: Arc::clone(queue), generation: inner.generation }
    }
}

/// An event stream that reads a [`Queue`].
pub struct QueueBody {
    queue: SharedQueue,
    generation: u64,
}

impl hyper::body::Body for QueueBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        let mut queue = lock(&self.queue);
        if queue.generation != self.generation {
            return Poll::Ready(None);
        }
        match queue.items.pop_front() {
            Some(message) => Poll::Ready(Some(Ok(Frame::data(event(&message))))),
            None if queue.closed => Poll::Ready(None),
            None => {
                queue.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}
