//! The forwarded ports of a connection (RNC-FR-PORT): a connection to a loopback
//! port of the laptop goes to the same port of the host.

use std::collections::HashMap;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

use crate::environment::protocol::{Message, Outbox};

pub struct Ports {
    outbox: Outbox,
    open: HashMap<u64, mpsc::UnboundedSender<Vec<u8>>>,
}

impl Ports {
    pub fn new(outbox: Outbox) -> Self {
        Self { outbox, open: HashMap::new() }
    }

    pub fn open(&mut self, stream: u64, port: u16) {
        // RNC-FR-PORT.
        if port < 1024 {
            self.outbox.send(Message::PortClose { stream }, Vec::new());
            return;
        }
        let (sender, mut waiting) = mpsc::unbounded_channel::<Vec<u8>>();
        self.open.insert(stream, sender);
        let outbox = self.outbox.clone();
        tauri::async_runtime::spawn(async move {
            // The loopback of the host and no other address.
            if let Ok(mut socket) = TcpStream::connect(("127.0.0.1", port)).await {
                let mut bytes = vec![0u8; 16 * 1024];
                loop {
                    tokio::select! {
                        read = socket.read(&mut bytes) => match read {
                            Ok(count) if count > 0 => {
                                let data = Message::PortData { stream };
                                outbox.send(data, bytes[..count].to_vec());
                            }
                            _ => break,
                        },
                        data = waiting.recv() => match data {
                            Some(data) if socket.write_all(&data).await.is_ok() => {}
                            _ => break,
                        },
                    }
                }
            }
            outbox.send(Message::PortClose { stream }, Vec::new());
        });
    }

    pub fn data(&mut self, stream: u64, body: Vec<u8>) {
        if let Some(open) = self.open.get(&stream) {
            let _ = open.send(body);
        }
    }

    pub fn close(&mut self, stream: u64) {
        self.open.remove(&stream);
    }
}
