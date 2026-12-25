//! A network with a rate, a delay, and a buffer. It works on the clock of the test,
//! so minutes of it take no time.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::sync::{mpsc, Semaphore};
use tokio::task::JoinSet;
use tokio::time::{sleep, sleep_until, Instant};

const PACKET: usize = 1400;

#[derive(Clone, Copy, Debug)]
pub struct Network {
    /// Bytes in a second.
    pub rate: u64,
    /// There and back.
    pub delay: Duration,
    /// What the network and the operating system take before a sender waits.
    pub buffer: usize,
}

pub const WEAK_CELLULAR: Network =
    Network { rate: 50_000, delay: Duration::from_millis(400), buffer: 2 * 1024 * 1024 };

pub const FOUR_G: Network =
    Network { rate: 1_000_000, delay: Duration::from_millis(100), buffer: 2 * 1024 * 1024 };

pub type Side = (ReadHalf<DuplexStream>, WriteHalf<DuplexStream>);

/// The bytes on their way. A drop is a lost link.
pub struct Path {
    _moves: JoinSet<()>,
    is_gone: Arc<AtomicBool>,
    rate: Arc<AtomicU64>,
}

impl Path {
    /// The network gets another rate under the connection.
    pub fn set_rate(&self, rate: u64) {
        self.rate.store(rate, Ordering::SeqCst);
    }

    /// The path is gone, and nobody says it: it takes bytes and brings none.
    pub fn vanish(&self) {
        self.is_gone.store(true, Ordering::SeqCst);
    }
}

impl Network {
    pub fn path(self) -> (Side, Side, Path) {
        let (near, near_end) = tokio::io::duplex(PACKET);
        let (far, far_end) = tokio::io::duplex(PACKET);
        let (from_near, to_near) = tokio::io::split(near_end);
        let (from_far, to_far) = tokio::io::split(far_end);
        let mut moves = JoinSet::new();
        let is_gone = Arc::new(AtomicBool::new(false));
        let rate = Arc::new(AtomicU64::new(self.rate));
        self.carry(&mut moves, from_near, to_far, is_gone.clone(), rate.clone());
        self.carry(&mut moves, from_far, to_near, is_gone.clone(), rate.clone());
        (tokio::io::split(near), tokio::io::split(far), Path { _moves: moves, is_gone, rate })
    }

    fn carry(
        self,
        moves: &mut JoinSet<()>,
        mut from: ReadHalf<DuplexStream>,
        mut to: WriteHalf<DuplexStream>,
        is_gone: Arc<AtomicBool>,
        rate: Arc<AtomicU64>,
    ) {
        let room = Arc::new(Semaphore::new(self.buffer));
        let (enters, mut waits) = mpsc::unbounded_channel();
        let (leaves, mut arrives) = mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
        moves.spawn(async move {
            let mut bytes = vec![0; PACKET];
            while let Ok(count @ 1..) = from.read(&mut bytes).await {
                let place = room.clone().acquire_many_owned(count as u32).await.unwrap();
                if enters.send((bytes[..count].to_vec(), place)).is_err() {
                    break;
                }
            }
        });
        moves.spawn(async move {
            while let Some((bytes, _place)) = waits.recv().await {
                sleep(Duration::from_secs_f64(
                    bytes.len() as f64 / rate.load(Ordering::SeqCst) as f64,
                ))
                .await;
                let _ = leaves.send((Instant::now() + self.delay / 2, bytes));
            }
        });
        moves.spawn(async move {
            while let Some((at, bytes)) = arrives.recv().await {
                sleep_until(at).await;
                if is_gone.load(Ordering::SeqCst) {
                    continue;
                }
                if to.write_all(&bytes).await.is_err() {
                    break;
                }
            }
            let _ = to.shutdown().await;
        });
    }
}
