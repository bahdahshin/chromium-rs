// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_key_logger_impl.{h,cc}`: the file-based `SSLKeyLogger`.
//!
//! The C++ class writes its lines on a background sequenced task runner, so
//! that a slow file (or a pipe that an antivirus reads slowly) does not block
//! the caller. Here the runner is one worker thread, which receives the tasks
//! in order through a channel: the file is opened or adopted there, and the
//! buffered lines are written there.
//!
//! The C++ `Core` is shared between the logger and the posted tasks. Here the
//! buffer is shared with an `Arc<Mutex<..>>`, and the worker owns the file.
//!
//! The worker is detached, as the C++ task runner is created with
//! `CONTINUE_ON_SHUTDOWN`: dropping the logger does not wait for the writes. The
//! lines that are already buffered are still written, since the worker runs the
//! tasks that are queued before it sees that the channel is closed.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use net_cert_s1::ssl_key_logger::SSLKeyLogger;

/// `kMaxOutstandingLines`. Bounds the number of lines that wait to be written,
/// to bound the memory used. Some antiviruses point the file at a pipe and then
/// read it too slowly. See https://crbug.com/566951 and
/// https://crbug.com/914880.
pub const MAX_OUTSTANDING_LINES: usize = 512;

/// The line written after lines were dropped, `# Some lines were dropped due to
/// slow writes.`.
const DROPPED_LINES_MESSAGE: &[u8] = b"# Some lines were dropped due to slow writes.\n";

/// The lines that wait to be written. `buffer_` and `lines_dropped_` in C++.
#[derive(Debug, Default)]
pub struct Buffer {
    lines: Vec<Vec<u8>>,
    lines_dropped: bool,
}

impl Buffer {
    /// Adds `line`, unless the buffer is full, in which case the lines are
    /// marked as dropped. Returns true if the buffer was empty before the call,
    /// which is when a flush must be scheduled.
    pub fn push_line(&mut self, line: &[u8]) -> bool {
        let was_empty = self.lines.is_empty();
        if self.lines.len() < MAX_OUTSTANDING_LINES {
            self.lines.push(line.to_vec());
        } else {
            self.lines_dropped = true;
        }
        was_empty
    }

    /// Takes the lines and the dropped flag, and leaves the buffer empty. This
    /// is the `std::swap` of `Flush()`.
    pub fn take(&mut self) -> (Vec<Vec<u8>>, bool) {
        let lines = std::mem::take(&mut self.lines);
        let lines_dropped = std::mem::replace(&mut self.lines_dropped, false);
        (lines, lines_dropped)
    }

    /// The number of lines waiting.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// True if no line waits.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// The work that the background runner does, in the order it was posted.
enum Task {
    /// `Core::SetFile`: the file is adopted. In C++ it is adopted on the
    /// calling thread, before any write is posted.
    SetFile(File),
    /// `Core::OpenFile`: opens the file for appending, on the background runner.
    OpenFile(PathBuf),
    /// `Core::Flush`: writes the buffered lines.
    Flush,
}

/// The state that the logger and the background runner share.
struct Shared {
    /// `lock_`, which guards `buffer_` and `lines_dropped_`.
    buffer: Mutex<Buffer>,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Buffer> {
        // A poisoned lock still holds a valid buffer, so the data is used.
        self.buffer.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `SSLKeyLoggerImpl`: writes each line to a file, as an NSS key log.
pub struct SSLKeyLoggerImpl {
    shared: Arc<Shared>,
    /// The tasks for the background runner. Dropped in `Drop`, so that the
    /// worker stops once the queued tasks are done.
    sender: Option<Sender<Task>>,
    /// The worker thread. It is detached, unless the tests wait for it.
    worker: Option<JoinHandle<()>>,
}

impl SSLKeyLoggerImpl {
    /// `SSLKeyLoggerImpl(path)`: writes to `path`, which is opened for appending
    /// in the background. Writes are scheduled in the background.
    pub fn new(path: &Path) -> Self {
        let logger = Self::start();
        logger.post(Task::OpenFile(path.to_path_buf()));
        logger
    }

    /// `SSLKeyLoggerImpl(file)`: writes to `file`, which is adopted. Writes are
    /// scheduled in the background.
    pub fn from_file(file: File) -> Self {
        let logger = Self::start();
        logger.post(Task::SetFile(file));
        logger
    }

    /// Starts the background worker. If the thread cannot be started, the
    /// logger keeps no worker, and the lines are dropped when they are flushed
    /// to a worker that never runs. This cannot happen in C++, where the task
    /// runner is always available.
    fn start() -> Self {
        let shared = Arc::new(Shared {
            buffer: Mutex::new(Buffer::default()),
        });
        let (sender, receiver) = mpsc::channel::<Task>();
        let worker_shared = Arc::clone(&shared);
        let worker = std::thread::Builder::new()
            .name("ssl-key-logger".to_string())
            .spawn(move || run_worker(&worker_shared, receiver))
            .ok();
        Self {
            shared,
            sender: Some(sender),
            worker,
        }
    }

    fn post(&self, task: Task) {
        if let Some(sender) = self.sender.as_ref() {
            // The worker is gone only if it could not be started.
            let _ = sender.send(task);
        }
    }

    /// Waits for the worker to write everything that is queued, and returns
    /// once it has stopped. This is not in C++: the logger never waits in
    /// `Drop`, so a caller that needs the writes on disk uses this instead.
    pub fn finish(mut self) {
        // Closing the channel stops the worker after its queued tasks.
        drop(self.sender.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for SSLKeyLoggerImpl {
    /// `~SSLKeyLoggerImpl()`. The worker is not waited for: the queued writes
    /// finish after this returns.
    fn drop(&mut self) {
        drop(self.sender.take());
    }
}

impl SSLKeyLogger for SSLKeyLoggerImpl {
    /// `WriteLine(line)`: queues `line`, followed by a newline when it is written.
    /// The buffer holds at most [`MAX_OUTSTANDING_LINES`] lines, and the lines
    /// after them are dropped.
    fn write_line(&mut self, line: &[u8]) {
        let was_empty = self.shared.lock().push_line(line);
        if was_empty {
            self.post(Task::Flush);
        }
    }
}

/// The body of the background runner: runs the tasks in order until the
/// channel is closed and empty. The file lives here, as the `file_` of `Core`
/// does.
fn run_worker(shared: &Shared, receiver: Receiver<Task>) {
    let mut file: Option<File> = None;
    for task in receiver {
        match task {
            Task::SetFile(adopted) => file = Some(adopted),
            Task::OpenFile(path) => {
                // DCHECK(!file_) in C++: the file is opened once.
                debug_assert!(file.is_none());
                // "Could not open" is logged in C++ at DVLOG(1). It is not
                // ported, and the lines are then dropped.
                file = OpenOptions::new().create(true).append(true).open(path).ok();
            }
            Task::Flush => flush(shared, file.as_mut()),
        }
    }
}

/// `Core::Flush()`: takes the buffered lines and writes them to `file`. Without
/// a file, the lines are discarded, as in C++.
fn flush(shared: &Shared, file: Option<&mut File>) {
    let (lines, lines_dropped) = shared.lock().take();
    let Some(file) = file else {
        return;
    };
    for line in &lines {
        // "%s\n": the bytes of the line, then a newline.
        let _ = file.write_all(line);
        let _ = file.write_all(b"\n");
    }
    if lines_dropped {
        let _ = file.write_all(DROPPED_LINES_MESSAGE);
    }
    let _ = file.flush();
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use net_cert_s1::ssl_key_logger::SSLKeyLogger;

    use super::{Buffer, SSLKeyLoggerImpl, MAX_OUTSTANDING_LINES};

    /// A temporary file path that is removed when the test ends.
    struct TempPath(PathBuf);

    impl TempPath {
        fn new() -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0);
            let name = format!(
                "ssl_key_logger_impl_{}_{}_{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed),
                nanos
            );
            Self(std::env::temp_dir().join(name))
        }
    }

    impl Drop for TempPath {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn buffer_keeps_at_most_the_outstanding_lines() {
        let mut buffer = Buffer::default();
        // The first line makes the buffer non-empty: that is when a flush is
        // scheduled.
        assert!(buffer.push_line(b"first"));
        assert!(!buffer.push_line(b"second"));
        for _ in 2..MAX_OUTSTANDING_LINES {
            assert!(!buffer.push_line(b"line"));
        }
        assert_eq!(MAX_OUTSTANDING_LINES, buffer.len());

        // The line after the limit is dropped, and the buffer does not grow.
        assert!(!buffer.push_line(b"dropped"));
        assert_eq!(MAX_OUTSTANDING_LINES, buffer.len());
        let (lines, lines_dropped) = buffer.take();
        assert_eq!(MAX_OUTSTANDING_LINES, lines.len());
        assert!(lines_dropped);
        assert!(buffer.is_empty());
        // Taking the lines clears the dropped flag.
        let (_, lines_dropped) = buffer.take();
        assert!(!lines_dropped);
    }

    #[test]
    fn writes_lines_to_a_path() {
        let temp = TempPath::new();
        let mut logger = SSLKeyLoggerImpl::new(&temp.0);
        logger.write_line(b"CLIENT_RANDOM 00 11");
        logger.write_line(b"second line");
        logger.finish();

        let contents = fs::read(&temp.0).expect("the log file exists");
        assert_eq!(
            b"CLIENT_RANDOM 00 11\nsecond line\n".as_slice(),
            contents.as_slice()
        );
    }

    #[test]
    fn appends_to_an_existing_file() {
        let temp = TempPath::new();
        fs::write(&temp.0, b"existing\n").expect("write the file");
        let mut logger = SSLKeyLoggerImpl::new(&temp.0);
        logger.write_line(b"new");
        logger.finish();

        let contents = fs::read(&temp.0).expect("the log file exists");
        assert_eq!(b"existing\nnew\n".as_slice(), contents.as_slice());
    }

    #[test]
    fn writes_to_an_adopted_file() {
        let temp = TempPath::new();
        let file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&temp.0)
            .expect("open the file");
        let mut logger = SSLKeyLoggerImpl::from_file(file);
        logger.write_line(b"adopted");
        logger.finish();

        let contents = fs::read(&temp.0).expect("the log file exists");
        assert_eq!(b"adopted\n".as_slice(), contents.as_slice());
    }

    #[test]
    fn a_path_that_cannot_be_opened_discards_the_lines() {
        let temp = TempPath::new();
        // A directory cannot be opened as a file for appending.
        fs::create_dir(&temp.0).expect("create a directory");
        let mut logger = SSLKeyLoggerImpl::new(&temp.0);
        logger.write_line(b"lost");
        logger.finish();
        assert!(temp.0.is_dir());
        assert_eq!(
            0,
            fs::read_dir(&temp.0).expect("read the directory").count()
        );
        let _ = fs::remove_dir(&temp.0);
    }
}
