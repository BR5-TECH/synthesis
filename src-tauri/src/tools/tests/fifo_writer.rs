//! A writer for a FIFO in a test, so that a read which opens the FIFO by
//! mistake gets data and returns, and the test fails at once instead of
//! waiting for ever.

use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// A thread that opens the FIFO to write, writes `x`, and closes it. The open
/// waits until a reader opens the FIFO.
pub(crate) struct FifoWriter {
    path: PathBuf,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl FifoWriter {
    /// Make the FIFO at `path` and start its writer.
    pub(crate) fn make(path: &Path) -> FifoWriter {
        let name = std::ffi::CString::new(path.to_str().expect("a UTF-8 path")).expect("no NUL");
        // SAFETY: `name` is a valid C string that lives through the call.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0, "the FIFO is made");
        let target = path.to_path_buf();
        let thread = std::thread::spawn(move || {
            // The test reads the FIFO only through the code under test, so the
            // writer touches the FIFO directly.
            if let Ok(mut fifo) = std::fs::OpenOptions::new().write(true).open(&target) {
                // A reader that already closed gives an error, which is fine.
                let _ = std::io::Write::write_all(&mut fifo, b"x");
            }
        });
        FifoWriter { path: path.to_path_buf(), thread: Some(thread) }
    }

    /// Open the FIFO to read without a wait, so the writer's open returns,
    /// then wait for the writer to end. The read end stays open until then,
    /// so the write has a reader.
    pub(crate) fn release(mut self) {
        let reader = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&self.path)
            .expect("the FIFO opens to read without a wait");
        if let Some(thread) = self.thread.take() {
            thread.join().expect("the writer ends");
        }
        drop(reader);
    }
}
