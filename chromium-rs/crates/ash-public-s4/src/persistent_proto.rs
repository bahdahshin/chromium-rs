// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A protocol message that is saved to a file, from
//! `ash/utility/persistent_proto.h` and `persistent_proto.cc`.
//!
//! The C++ class runs its file reads and writes on a sequenced thread-pool task
//! runner, and reports back on the calling thread. Here the reads and writes run
//! on one worker thread, which is started with the [`PersistentProto`]. The
//! reports are posted back to the [`TaskQueue`] that the object was made with,
//! with a [`RemotePoster`]. They run when that queue runs, as the C++ replies
//! run on the sequence of the caller.
//!
//! Two differences from C++ follow from the threads:
//!
//! - Histograms are recorded through a [`HistogramRecorder`] that is `Send`,
//!   instead of the global UMA functions. The `Histograms` of chromium-base are
//!   not `Send`, so they cannot be used from the worker. A caller passes a
//!   recorder that records into them from its own thread.
//! - The callbacks are `Send`, because they run on the queue thread after the
//!   worker has passed them on.
//!
//! The protocol message type implements [`PersistentMessage`] in place of the
//! generated `ParseFromString` and `SerializeToString`.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use chromium_base::task::{RemotePoster, TaskQueue};
use chromium_base::time::TimeDelta;

/// The messages that a [`PersistentProto`] holds. `Default` is the empty message.
pub trait PersistentMessage: Default + Send + 'static {
    /// `ParseFromString`: replaces the fields with the ones in `bytes`. Returns
    /// false if the bytes are not a valid message.
    fn parse_from_bytes(&mut self, bytes: &[u8]) -> bool;

    /// `SerializeToString`. Returns `None` if the message cannot be serialized.
    fn serialize_to_bytes(&self) -> Option<Vec<u8>>;
}

/// Records a histogram sample, as `base::UmaHistogramEnumeration` does. It is
/// `Send` so that the worker-side completions can use it.
pub type HistogramRecorder = Arc<dyn Fn(&str, i64) + Send + Sync>;

/// `PersistentProto::ReadStatus`, the histogram name `Apps.AppList.PersistentProto.ReadStatus`.
pub const READ_STATUS_HISTOGRAM: &str = "Apps.AppList.PersistentProto.ReadStatus";
/// `Apps.AppList.PersistentProto.WriteStatus`.
pub const WRITE_STATUS_HISTOGRAM: &str = "Apps.AppList.PersistentProto.WriteStatus";

/// The internal types and functions, as `ash::internal`.
pub mod internal {
    use std::fs;
    use std::io::Write;
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::PersistentMessage;

    /// The result of reading a backing file from disk. These values persist to
    /// logs. Entries should not be renumbered and numeric values should never be
    /// reused.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum ReadStatus {
        Ok = 0,
        Missing = 1,
        ReadError = 2,
        ParseError = 3,
        /// Unused. It was used when no read was required.
        Noop = 4,
    }

    /// The result of writing a backing file to disk. These values persist to
    /// logs. Entries should not be renumbered and numeric values should never be
    /// reused.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum WriteStatus {
        Ok = 0,
        WriteError = 1,
        SerializationError = 2,
    }

    /// `Read<T>`: reads and parses the file at `filepath`. The message is
    /// returned only with `ReadStatus::Ok`.
    pub fn read<T: PersistentMessage>(filepath: &Path) -> (ReadStatus, Option<Box<T>>) {
        if !filepath.exists() {
            return (ReadStatus::Missing, None);
        }
        let Ok(proto_bytes) = fs::read(filepath) else {
            return (ReadStatus::ReadError, None);
        };
        let mut proto = Box::<T>::default();
        if !proto.parse_from_bytes(&proto_bytes) {
            return (ReadStatus::ParseError, None);
        }
        (ReadStatus::Ok, Some(proto))
    }

    static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

    /// `Write`: writes `proto_str` to `filepath` as `ImportantFileWriter` does:
    /// a temporary file in the same directory, with mode 0600 as `mkstemp`
    /// creates it, is renamed over the file. The directory is created if it is
    /// missing.
    pub fn write(filepath: &Path, proto_str: &[u8]) -> WriteStatus {
        if let Some(directory) = filepath.parent() {
            if !directory.is_dir() {
                let _ = fs::create_dir_all(directory);
            }
        }
        if write_file_atomically(filepath, proto_str).is_err() {
            return WriteStatus::WriteError;
        }
        WriteStatus::Ok
    }

    fn write_file_atomically(filepath: &Path, data: &[u8]) -> std::io::Result<()> {
        let file_name = filepath
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let counter = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
        let temp_path =
            filepath.with_file_name(format!("{file_name}.tmp-{}-{counter}", std::process::id()));
        let result =
            create_and_write(&temp_path, data).and_then(|()| fs::rename(&temp_path, filepath));
        if result.is_err() {
            let _ = fs::remove_file(&temp_path);
        }
        result
    }

    fn create_and_write(path: &Path, data: &[u8]) -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(data)?;
        file.sync_all()
    }
}

use internal::{ReadStatus, WriteStatus};

/// A message that is read from a file when it is initialized, and is written back
/// to it on request.
///
/// Until the read completes, [`PersistentProto::has_value`] is false and the
/// value is absent. Register an init callback to learn when it completes.
///
/// Writes are requested with [`PersistentProto::queue_write`], which delays the
/// write for the write delay so that several updates are saved together, and with
/// [`PersistentProto::start_write`], which writes as soon as the worker can.
pub struct PersistentProto<T: PersistentMessage> {
    shared: Shared<T>,
    jobs: Sender<Job<T>>,
    // The worker stops when this handle and the jobs in it are gone.
    _worker: JoinHandle<()>,
}

/// State that is shared with the worker and with the completions.
struct Inner<T> {
    path: PathBuf,
    write_delay: TimeDelta,
    initialized: bool,
    write_is_queued: bool,
    purge_after_reading: bool,
    proto: Option<Box<T>>,
    on_init: Vec<Box<dyn FnOnce() + Send>>,
    on_write: Vec<Box<dyn FnMut(bool) + Send>>,
    record: HistogramRecorder,
    /// Jobs that are posted to the worker and not completed yet.
    pending: usize,
    /// Set when the [`PersistentProto`] is dropped. The C++ replies are bound
    /// to weak pointers, so after this no reply and no queued write runs.
    detached: bool,
}

type Shared<T> = Arc<Mutex<Inner<T>>>;

/// A unit of work for the worker thread.
enum Job<T> {
    /// Reads the file, then reports to the queue.
    Read {
        shared: Shared<T>,
        jobs: Sender<Job<T>>,
    },
    /// Writes bytes to the file, then reports to the queue.
    Write {
        shared: Shared<T>,
        path: PathBuf,
        bytes: Vec<u8>,
    },
    /// Waits for the write delay, then asks the queue to write the message.
    Queued {
        shared: Shared<T>,
        jobs: Sender<Job<T>>,
        delay: TimeDelta,
    },
}

/// The report from the worker. It runs on the queue thread, as `PostTaskAndReply`.
fn lock<T>(shared: &Shared<T>) -> MutexGuard<'_, Inner<T>> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The worker loop: runs the jobs in order, and posts each report to the queue.
fn run_worker<T: PersistentMessage>(jobs: Receiver<Job<T>>, poster: RemotePoster) {
    while let Ok(job) = jobs.recv() {
        match job {
            Job::Read { shared, jobs } => {
                let path = lock(&shared).path.clone();
                let result = internal::read::<T>(&path);
                poster.post(move || on_read_complete(&shared, &jobs, result));
            }
            Job::Write {
                shared,
                path,
                bytes,
            } => {
                let status = internal::write(&path, &bytes);
                poster.post(move || on_write_complete(&shared, status));
            }
            Job::Queued {
                shared,
                jobs,
                delay,
            } => {
                if delay > TimeDelta::ZERO {
                    std::thread::sleep(Duration::from_micros(
                        u64::try_from(delay.in_micros()).unwrap_or(0),
                    ));
                }
                // `OnQueueWrite` runs on the queue, which clears the flag and writes.
                poster.post(move || on_queue_write(&shared, &jobs));
            }
        }
    }
}

/// `OnReadComplete`.
fn on_read_complete<T: PersistentMessage>(
    shared: &Shared<T>,
    jobs: &Sender<Job<T>>,
    result: (ReadStatus, Option<Box<T>>),
) {
    let (status, proto) = result;
    let record = {
        let mut inner = lock(shared);
        if inner.detached {
            return;
        }
        inner.pending -= 1;
        inner.record.clone()
    };
    record(READ_STATUS_HISTOGRAM, status as i64);

    let mut needs_write = false;
    let mut purge = false;
    let init_callbacks = {
        let mut inner = lock(shared);
        if status == ReadStatus::Ok {
            inner.proto = proto;
        } else {
            inner.proto = Some(Box::default());
            needs_write = true;
        }
        if inner.purge_after_reading {
            inner.proto = Some(Box::default());
            inner.purge_after_reading = false;
            purge = true;
        }
        inner.initialized = true;
        std::mem::take(&mut inner.on_init)
    };
    if needs_write {
        queue_write(shared, jobs);
    }
    if purge {
        start_write(shared, jobs);
    }
    for callback in init_callbacks {
        callback();
    }
}

/// `OnWriteComplete`: records the status, and calls the write callbacks.
fn on_write_complete<T: PersistentMessage>(shared: &Shared<T>, status: WriteStatus) {
    let record = {
        let mut inner = lock(shared);
        if inner.detached {
            return;
        }
        inner.pending -= 1;
        inner.record.clone()
    };
    record(WRITE_STATUS_HISTOGRAM, status as i64);
    notify_write(shared, status == WriteStatus::Ok);
}

/// Calls the write callbacks with `success`. They run without the lock, so that
/// they may use the object.
fn notify_write<T: PersistentMessage>(shared: &Shared<T>, success: bool) {
    let mut callbacks = std::mem::take(&mut lock(shared).on_write);
    for callback in &mut callbacks {
        callback(success);
    }
    let mut inner = lock(shared);
    callbacks.append(&mut inner.on_write);
    inner.on_write = callbacks;
}

/// `OnQueueWrite`: the write delay has passed. Clears the queued flag, then writes.
fn on_queue_write<T: PersistentMessage>(shared: &Shared<T>, jobs: &Sender<Job<T>>) {
    // Reset the queued flag before writing. Updates made after this point
    // queue another write, so none is lost.
    {
        let mut inner = lock(shared);
        if inner.detached {
            return;
        }
        inner.write_is_queued = false;
        inner.pending -= 1;
    }
    start_write(shared, jobs);
}

/// `QueueWrite`: writes the message after the write delay. Calls while a write is
/// already queued do nothing.
fn queue_write<T: PersistentMessage>(shared: &Shared<T>, jobs: &Sender<Job<T>>) {
    let delay = {
        let mut inner = lock(shared);
        if inner.proto.is_none() {
            debug_assert!(inner.proto.is_some());
            return;
        }
        // If a save is already queued, do nothing.
        if inner.write_is_queued {
            return;
        }
        inner.write_is_queued = true;
        inner.pending += 1;
        inner.write_delay
    };
    let _ = jobs.send(Job::Queued {
        shared: Arc::clone(shared),
        jobs: jobs.clone(),
        delay,
    });
}

/// `StartWrite`: serializes the message, and writes it as soon as the worker can.
fn start_write<T: PersistentMessage>(shared: &Shared<T>, jobs: &Sender<Job<T>>) {
    let (bytes, path) = {
        let inner = lock(shared);
        let Some(proto) = inner.proto.as_ref() else {
            debug_assert!(inner.proto.is_some());
            return;
        };
        (proto.serialize_to_bytes(), inner.path.clone())
    };
    // Serialize before the job is posted, so the job holds bytes and not the message.
    let bytes = match bytes {
        Some(bytes) => bytes,
        None => {
            on_write_complete_direct(shared, WriteStatus::SerializationError);
            Vec::new()
        }
    };
    lock(shared).pending += 1;
    let _ = jobs.send(Job::Write {
        shared: Arc::clone(shared),
        path,
        bytes,
    });
}

/// `OnWriteComplete` for a status known on the calling thread, such as a
/// serialization error. It does not count as a job.
fn on_write_complete_direct<T: PersistentMessage>(shared: &Shared<T>, status: WriteStatus) {
    let record = lock(shared).record.clone();
    record(WRITE_STATUS_HISTOGRAM, status as i64);
    notify_write(shared, status == WriteStatus::Ok);
}

impl<T: PersistentMessage> Drop for PersistentProto<T> {
    /// The C++ replies are bound to weak pointers of the object, so they do not
    /// run after it is destroyed. Here the callbacks are dropped, and the
    /// replies check `detached`. A write that is already posted still reaches
    /// the file, as in C++.
    fn drop(&mut self) {
        let (on_init, on_write) = {
            let mut inner = lock(&self.shared);
            inner.detached = true;
            (
                std::mem::take(&mut inner.on_init),
                std::mem::take(&mut inner.on_write),
            )
        };
        drop(on_init);
        drop(on_write);
    }
}

impl<T: PersistentMessage> PersistentProto<T> {
    /// The constructor. `queue` receives the reports, and must run for them to
    /// be handled. `write_delay` is how long `queue_write` waits.
    pub fn new(
        queue: &TaskQueue,
        path: PathBuf,
        write_delay: TimeDelta,
        record: HistogramRecorder,
    ) -> Self {
        let shared = Arc::new(Mutex::new(Inner {
            path,
            write_delay,
            initialized: false,
            write_is_queued: false,
            purge_after_reading: false,
            proto: None,
            on_init: Vec::new(),
            on_write: Vec::new(),
            record,
            pending: 0,
            detached: false,
        }));
        let (jobs, receiver) = channel();
        let poster = queue.remote_poster();
        let worker = std::thread::spawn(move || run_worker(receiver, poster));
        PersistentProto {
            shared,
            jobs,
            _worker: worker,
        }
    }

    /// `Init`: reads the backing file. The read completes later, on the queue.
    pub fn init(&self) {
        lock(&self.shared).pending += 1;
        let _ = self.jobs.send(Job::Read {
            shared: Arc::clone(&self.shared),
            jobs: self.jobs.clone(),
        });
    }

    /// `RegisterOnInit` and `RegisterOnInitUnsafe`. The callback runs once, when
    /// the read completes. There is no subscription to cancel, as the C++ one
    /// gives: a callback that is registered after the read is never run.
    pub fn register_on_init(&self, on_init: impl FnOnce() + Send + 'static) {
        lock(&self.shared).on_init.push(Box::new(on_init));
    }

    /// `RegisterOnWriteUnsafe`: the callback runs each time a write finishes,
    /// with whether it succeeded.
    pub fn register_on_write(&self, on_write: impl FnMut(bool) + Send + 'static) {
        lock(&self.shared).on_write.push(Box::new(on_write));
    }

    /// `initialized()`: whether the read has completed.
    pub fn initialized(&self) -> bool {
        lock(&self.shared).initialized
    }

    /// `has_value()` and the `bool` conversion: whether the message is there.
    pub fn has_value(&self) -> bool {
        lock(&self.shared).proto.is_some()
    }

    /// `get()`: calls `f` with the message, or with `None` before it is read.
    ///
    /// The object is locked while `f` runs, so `f` must not call other methods
    /// of this `PersistentProto`: that would wait for the lock forever.
    pub fn with_value<R>(&self, f: impl FnOnce(Option<&T>) -> R) -> R {
        let inner = lock(&self.shared);
        f(inner.proto.as_deref())
    }

    /// `get()` for a change: calls `f` with the message, or with `None` before it
    /// is read. As for [`PersistentProto::with_value`], `f` must not call other
    /// methods of this object.
    pub fn with_value_mut<R>(&self, f: impl FnOnce(Option<&mut T>) -> R) -> R {
        let mut inner = lock(&self.shared);
        f(inner.proto.as_deref_mut())
    }

    /// `operator->`: calls `f` with the message. `f` must not call other methods
    /// of this object, as for [`PersistentProto::with_value`].
    ///
    /// # Panics
    ///
    /// Panics before the message is there, as the C++ `CHECK(proto_)` does.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let inner = lock(&self.shared);
        let Some(proto) = inner.proto.as_deref() else {
            panic!("the message is not read yet");
        };
        f(proto)
    }

    /// `operator->` for a change. `f` must not call other methods of this object.
    ///
    /// # Panics
    ///
    /// Panics before the message is there, as the C++ `CHECK(proto_)` does.
    pub fn with_mut<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        let mut inner = lock(&self.shared);
        let Some(proto) = inner.proto.as_deref_mut() else {
            panic!("the message is not read yet");
        };
        f(proto)
    }

    /// `QueueWrite`: writes the message after the write delay. Calls made while a
    /// write is already queued do nothing.
    pub fn queue_write(&self) {
        queue_write(&self.shared, &self.jobs);
    }

    /// `StartWrite`: writes the message as soon as the worker can.
    pub fn start_write(&self) {
        start_write(&self.shared, &self.jobs);
    }

    /// `Purge`: clears the message from memory and from disk. If the file is not
    /// read yet, it is cleared after the read, and written at once.
    pub fn purge(&self) {
        let has_proto = {
            let mut inner = lock(&self.shared);
            if inner.proto.is_some() {
                inner.proto = Some(Box::default());
                true
            } else {
                inner.purge_after_reading = true;
                false
            }
        };
        if has_proto {
            self.start_write();
        }
    }

    /// The number of jobs that are posted and not reported yet. Tests run the
    /// queue until this is zero.
    pub fn pending_operations(&self) -> usize {
        lock(&self.shared).pending
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A counter for the unique names of the test directories.
    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    /// Returns a fresh directory for a test, under the system temporary directory.
    fn unique_test_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let counter = NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "ash-public-s4-{name}-{}-{nanos}-{counter}",
            std::process::id()
        ))
    }

    /// A test message like `TestProto`: `optional int64 value = 1`.
    #[derive(Debug, Default, Clone, PartialEq, Eq)]
    struct TestProto {
        value: i64,
        has_value: bool,
    }

    impl TestProto {
        fn set_value(&mut self, value: i64) {
            self.value = value;
            self.has_value = true;
        }
    }

    /// Reads one base-128 varint from `bytes` at `*pos`.
    fn read_varint(bytes: &[u8], pos: &mut usize) -> Option<u64> {
        let mut result = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = *bytes.get(*pos)?;
            *pos += 1;
            result |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(result);
            }
        }
        None
    }

    impl PersistentMessage for TestProto {
        fn parse_from_bytes(&mut self, bytes: &[u8]) -> bool {
            let mut parsed = TestProto::default();
            let mut pos = 0;
            while pos < bytes.len() {
                let Some(tag) = read_varint(bytes, &mut pos) else {
                    return false;
                };
                let (field, wire_type) = (tag >> 3, tag & 7);
                match (field, wire_type) {
                    (1, 0) => {
                        let Some(value) = read_varint(bytes, &mut pos) else {
                            return false;
                        };
                        parsed.set_value(value as i64);
                    }
                    (_, 0) => {
                        if read_varint(bytes, &mut pos).is_none() {
                            return false;
                        }
                    }
                    (_, 1) => {
                        if pos + 8 > bytes.len() {
                            return false;
                        }
                        pos += 8;
                    }
                    (_, 2) => {
                        let Some(len) = read_varint(bytes, &mut pos) else {
                            return false;
                        };
                        let Some(end) = usize::try_from(len)
                            .ok()
                            .and_then(|len| pos.checked_add(len))
                            .filter(|end| *end <= bytes.len())
                        else {
                            return false;
                        };
                        pos = end;
                    }
                    (_, 5) => {
                        if pos + 4 > bytes.len() {
                            return false;
                        }
                        pos += 4;
                    }
                    _ => return false,
                }
            }
            *self = parsed;
            true
        }

        fn serialize_to_bytes(&self) -> Option<Vec<u8>> {
            let mut out = Vec::new();
            if self.has_value {
                out.push(0x08);
                let mut value = self.value as u64;
                loop {
                    let byte = (value & 0x7f) as u8;
                    value >>= 7;
                    if value == 0 {
                        out.push(byte);
                        break;
                    }
                    out.push(byte | 0x80);
                }
            }
            Some(out)
        }
    }

    /// The histogram samples and the counters of one test.
    #[derive(Clone, Default)]
    struct Recorded(Arc<Mutex<Vec<(String, i64)>>>);

    impl Recorded {
        fn recorder(&self) -> HistogramRecorder {
            let samples = Arc::clone(&self.0);
            Arc::new(move |name: &str, sample: i64| {
                samples
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push((name.to_string(), sample));
            })
        }

        fn count(&self, name: &str, sample: i64) -> usize {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .filter(|(recorded, value)| recorded == name && *value == sample)
                .count()
        }
    }

    /// Counts the callbacks, as the fixture of the C++ test does.
    #[derive(Clone, Default)]
    struct Counts {
        reads: Arc<Mutex<u32>>,
        writes: Arc<Mutex<u32>>,
        write_successes: Arc<Mutex<bool>>,
    }

    impl Counts {
        fn read(&self) -> u32 {
            *self.reads.lock().unwrap_or_else(PoisonError::into_inner)
        }

        fn write(&self) -> u32 {
            *self.writes.lock().unwrap_or_else(PoisonError::into_inner)
        }

        fn reset_writes(&self) {
            *self.writes.lock().unwrap_or_else(PoisonError::into_inner) = 0;
        }

        fn register(&self, proto: &PersistentProto<TestProto>) {
            let reads = Arc::clone(&self.reads);
            proto.register_on_init(move || {
                *reads.lock().unwrap_or_else(PoisonError::into_inner) += 1;
            });
            let writes = Arc::clone(&self.writes);
            let successes = Arc::clone(&self.write_successes);
            proto.register_on_write(move |success| {
                // `ASSERT_TRUE(success)` in the C++ fixture.
                assert!(success, "a write failed");
                *successes.lock().unwrap_or_else(PoisonError::into_inner) = success;
                *writes.lock().unwrap_or_else(PoisonError::into_inner) += 1;
            });
        }
    }

    /// Runs the queue until every job of `proto` is reported: `Wait()`.
    fn wait(queue: &TaskQueue, proto: &PersistentProto<TestProto>) {
        loop {
            queue.run_until_idle();
            if proto.pending_operations() == 0 {
                break;
            }
            assert!(
                queue.run_until_remote_task(Duration::from_secs(10)),
                "a job was not reported"
            );
        }
    }

    /// A fixture: the directory, the queue, the histograms and the counters.
    struct Fixture {
        dir: PathBuf,
        queue: TaskQueue,
        recorded: Recorded,
        counts: Counts,
    }

    impl Fixture {
        fn new(name: &str) -> Fixture {
            let dir = unique_test_dir(name);
            fs::create_dir_all(&dir).expect("create the test directory");
            Fixture {
                dir,
                queue: TaskQueue::default(),
                recorded: Recorded::default(),
                counts: Counts::default(),
            }
        }

        fn path(&self) -> PathBuf {
            self.dir.join("proto")
        }

        fn make(&self) -> PersistentProto<TestProto> {
            let proto = PersistentProto::new(
                &self.queue,
                self.path(),
                TimeDelta::ZERO,
                self.recorded.recorder(),
            );
            self.counts.register(&proto);
            proto
        }

        fn read_from_disk(&self) -> TestProto {
            let bytes = fs::read(self.path()).expect("the file exists");
            let mut proto = TestProto::default();
            assert!(proto.parse_from_bytes(&bytes));
            proto
        }

        fn write_to_disk(&self, proto: &TestProto) {
            let bytes = proto.serialize_to_bytes().expect("serializes");
            fs::write(self.path(), bytes).expect("write the file");
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn initialization() {
        let fixture = Fixture::new("initialization");
        let proto = fixture.make();
        proto.init();
        assert!(!proto.has_value());
        wait(&fixture.queue, &proto);
        assert!(proto.has_value());
    }

    #[test]
    fn bool_tests() {
        let fixture = Fixture::new("bool-tests");
        let proto = fixture.make();
        proto.init();
        assert!(!proto.has_value());
        assert!(!proto.initialized());
        wait(&fixture.queue, &proto);
        assert!(proto.has_value());
        assert!(proto.initialized());
    }

    #[test]
    fn getters() {
        let fixture = Fixture::new("getters");
        let proto = fixture.make();
        proto.init();
        wait(&fixture.queue, &proto);
        // The value is the default, as in C++.
        assert_eq!(proto.with(|message| message.value), 0);
        proto.with_mut(|message| message.set_value(1));
        assert_eq!(proto.with(|message| message.value), 1);
        assert_eq!(
            proto.with_value(|message| message.map(|m| m.value)),
            Some(1)
        );
    }

    #[test]
    fn read_writes_the_in_memory_message() {
        let fixture = Fixture::new("read");
        let proto = fixture.make();
        proto.init();
        // The message is absent until the read completes.
        assert!(!proto.has_value());
        wait(&fixture.queue, &proto);
        assert_eq!(fixture.recorded.count(READ_STATUS_HISTOGRAM, 1), 1);
        assert_eq!(fixture.counts.read(), 1);
        assert_eq!(fixture.counts.write(), 1);

        proto.with_mut(|message| message.set_value(12345));
        proto.start_write();
        wait(&fixture.queue, &proto);
        assert_eq!(fixture.counts.write(), 2);
        let written = fixture.read_from_disk();
        assert_eq!(written.value, 12345);
    }

    #[test]
    fn read_invalid_proto() {
        let fixture = Fixture::new("read-invalid");
        fs::write(fixture.path(), b"this isn't a valid proto").expect("write the file");
        let proto = fixture.make();
        proto.init();
        wait(&fixture.queue, &proto);
        assert_eq!(fixture.recorded.count(READ_STATUS_HISTOGRAM, 3), 1);
        assert_eq!(fixture.counts.read(), 1);
        assert_eq!(fixture.counts.write(), 1);
    }

    #[test]
    fn write_loads_the_on_disk_message() {
        let fixture = Fixture::new("write");
        let mut test_proto = TestProto::default();
        test_proto.set_value(12345);
        fixture.write_to_disk(&test_proto);

        let proto = fixture.make();
        proto.init();
        wait(&fixture.queue, &proto);
        assert_eq!(fixture.recorded.count(READ_STATUS_HISTOGRAM, 0), 1);
        assert_eq!(fixture.counts.read(), 1);
        assert_eq!(fixture.counts.write(), 0);
        assert!(proto.has_value());
        assert_eq!(proto.with(|message| message.clone()), test_proto);
    }

    #[test]
    fn multiple_writes() {
        let fixture = Fixture::new("multiple");
        let proto = fixture.make();
        proto.init();
        wait(&fixture.queue, &proto);
        assert_eq!(fixture.counts.write(), 1);
        for i in 1..=10i64 {
            proto.with_mut(|message| message.set_value(i * i));
            proto.start_write();
            wait(&fixture.queue, &proto);
            assert_eq!(fixture.counts.write(), (i + 1) as u32);
            assert_eq!(fixture.read_from_disk().value, i * i);
        }
    }

    #[test]
    fn queued_writes_are_batched() {
        let fixture = Fixture::new("queue-writes");
        let proto = fixture.make();
        proto.init();
        wait(&fixture.queue, &proto);
        assert_eq!(fixture.counts.write(), 1);

        // Three successive `start_write` calls give three writes.
        fixture.counts.reset_writes();
        for _ in 0..3 {
            proto.start_write();
        }
        wait(&fixture.queue, &proto);
        assert_eq!(fixture.counts.write(), 3);

        // Three successive `queue_write` calls give one write.
        fixture.counts.reset_writes();
        for _ in 0..3 {
            proto.queue_write();
        }
        wait(&fixture.queue, &proto);
        assert_eq!(fixture.counts.write(), 1);
    }

    #[test]
    fn purge_clears_the_file_and_the_message() {
        let fixture = Fixture::new("purge");
        let mut test_proto = TestProto::default();
        test_proto.set_value(7);
        fixture.write_to_disk(&test_proto);

        let proto = fixture.make();
        proto.purge();
        proto.init();
        wait(&fixture.queue, &proto);
        // The file is read, then cleared and written again.
        assert_eq!(proto.with(|message| message.clone()), TestProto::default());
        assert!(!fixture.read_from_disk().has_value);
    }

    #[test]
    fn serialization_error_is_reported_as_in_cpp() {
        #[derive(Default)]
        struct Unserializable;
        impl PersistentMessage for Unserializable {
            fn parse_from_bytes(&mut self, _bytes: &[u8]) -> bool {
                true
            }
            fn serialize_to_bytes(&self) -> Option<Vec<u8>> {
                None
            }
        }
        let fixture = Fixture::new("serialize");
        let proto: PersistentProto<Unserializable> = PersistentProto::new(
            &fixture.queue,
            fixture.path(),
            TimeDelta::ZERO,
            fixture.recorded.recorder(),
        );
        proto.init();
        loop {
            fixture.queue.run_until_idle();
            if proto.pending_operations() == 0 {
                break;
            }
            assert!(fixture.queue.run_until_remote_task(Duration::from_secs(10)));
        }
        // The serialization error is recorded, and the empty bytes are written.
        assert_eq!(fixture.recorded.count(WRITE_STATUS_HISTOGRAM, 2), 1);
        assert_eq!(fixture.recorded.count(WRITE_STATUS_HISTOGRAM, 0), 1);
    }

    #[test]
    fn replies_do_not_run_after_the_object_is_dropped() {
        let fixture = Fixture::new("dropped");
        let proto = fixture.make();
        proto.init();
        // The read is posted to the worker. Its reply must not run once the
        // object is gone, as the C++ reply is bound to a weak pointer.
        drop(proto);
        assert!(
            fixture.queue.run_until_remote_task(Duration::from_secs(10)),
            "the read was not reported"
        );
        fixture.queue.run_until_idle();
        assert_eq!(fixture.counts.read(), 0);
        assert_eq!(fixture.counts.write(), 0);
        assert_eq!(fixture.recorded.count(READ_STATUS_HISTOGRAM, 1), 0);
    }
}
