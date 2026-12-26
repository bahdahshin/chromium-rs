// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The delayed, atomic file writer that `SeedReaderWriter` uses, which is
//! `base::ImportantFileWriter` (`base/files/important_file_writer.h`) for the
//! seed file.
//!
//! The stand-in in `components-prefs-s1` is not enough for the seed file. It
//! always waits 10 seconds, where the seed file waits 1 second, and it has no
//! way to report that the data could not be serialized, which the seed file
//! needs for its write count. It also writes its temporary file under a fixed
//! name with default permissions. This writer does the same as C++ on those
//! points.
//!
//! The write runs on the calling sequence, where C++ runs it on the file task
//! runner. A timer is a task posted to a [`TaskQueue`], or a [`OneShotTimer`]
//! that a test supplies.
//!
//! This is not a port of `important_file_writer.cc`. It is not counted in
//! `PORTED.tsv`.

use std::cell::{Cell, RefCell};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// The data producer of `ImportantFileWriter::BackgroundDataProducerCallback`.
/// `None` means that the data could not be serialized: nothing is written, and
/// the `after` callback does not run.
pub type DataProducer = Box<dyn FnOnce() -> Option<Vec<u8>>>;

/// A callback that runs before the next write.
type BeforeWrite = Box<dyn FnOnce()>;

/// A callback that runs after the next write, with whether it succeeded.
type AfterWrite = Box<dyn FnOnce(bool)>;

/// `base::OneShotTimer`: runs a task once after a delay.
pub trait OneShotTimer {
    /// Starts the timer. A task that is already running is replaced.
    fn start(&self, delay: TimeDelta, task: Box<dyn FnOnce()>);
    /// Stops the timer. The task does not run.
    fn stop(&self);
    /// Whether the task is waiting to run.
    fn is_running(&self) -> bool;
}

/// A [`OneShotTimer`] that posts its task to a [`TaskQueue`].
pub struct QueueTimer {
    queue: TaskQueue,
    id: Cell<Option<TaskId>>,
}

impl QueueTimer {
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            id: Cell::new(None),
        }
    }
}

impl OneShotTimer for QueueTimer {
    fn start(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        self.stop();
        self.id.set(Some(self.queue.post_delayed(delay, task)));
    }

    fn stop(&self) {
        if let Some(id) = self.id.take() {
            self.queue.cancel(id);
        }
    }

    fn is_running(&self) -> bool {
        self.id.get().is_some_and(|id| self.queue.is_pending(id))
    }
}

/// `ImportantFileWriter::BackgroundDataSerializer`. The writer asks for the
/// producer when a scheduled write runs.
pub trait SeedDataSerializer {
    /// Returns the producer of the data to write. Called once per write, on the
    /// sequence of the writer. The implementation registers the callbacks of
    /// that write on `writer`.
    fn get_serialized_data_producer_for_background_sequence(
        &self,
        writer: &SeedFileWriter,
    ) -> DataProducer;
}

struct Inner {
    path: PathBuf,
    queue: TaskQueue,
    commit_interval: TimeDelta,
    timer: RefCell<Rc<dyn OneShotTimer>>,
    serializer: RefCell<Option<Weak<dyn SeedDataSerializer>>>,
    before_next_write: RefCell<Option<BeforeWrite>>,
    after_next_write: RefCell<Option<AfterWrite>>,
    previous_data_size: Cell<usize>,
}

/// Writes a file atomically after a delay. Clones share the same writer.
#[derive(Clone)]
pub struct SeedFileWriter(Rc<Inner>);

impl SeedFileWriter {
    /// `ImportantFileWriter(path, task_runner, commit_interval)`. The default
    /// timer posts to `queue`.
    pub fn new(path: PathBuf, queue: TaskQueue, commit_interval: TimeDelta) -> Self {
        let timer: Rc<dyn OneShotTimer> = Rc::new(QueueTimer::new(queue.clone()));
        Self(Rc::new(Inner {
            path,
            queue,
            commit_interval,
            timer: RefCell::new(timer),
            serializer: RefCell::new(None),
            before_next_write: RefCell::new(None),
            after_next_write: RefCell::new(None),
            previous_data_size: Cell::new(0),
        }))
    }

    /// The file that is written.
    pub fn path(&self) -> &Path {
        &self.0.path
    }

    /// The size of the data written last, or 0.
    pub fn previous_data_size(&self) -> usize {
        self.0.previous_data_size.get()
    }

    /// `ImportantFileWriter::SetTimerForTesting()`: the timer used from now on.
    pub fn set_timer_for_testing(&self, timer: Rc<dyn OneShotTimer>) {
        *self.0.timer.borrow_mut() = timer;
    }

    fn timer(&self) -> Rc<dyn OneShotTimer> {
        self.0.timer.borrow().clone()
    }

    /// `ImportantFileWriter::HasPendingWrite()`: whether the timer is running.
    pub fn has_pending_write(&self) -> bool {
        self.timer().is_running()
    }

    /// `ScheduleWriteWithBackgroundDataSerializer()`. Keeps `serializer` for the
    /// next write and starts the timer when it is not running. Writes that are
    /// already scheduled use the new serializer.
    pub fn schedule_write_with_background_data_serializer(
        &self,
        serializer: Weak<dyn SeedDataSerializer>,
    ) {
        *self.0.serializer.borrow_mut() = Some(serializer);
        let timer = self.timer();
        if !timer.is_running() {
            let weak = Rc::downgrade(&self.0);
            timer.start(
                self.0.commit_interval,
                Box::new(move || {
                    if let Some(inner) = weak.upgrade() {
                        SeedFileWriter(inner).do_scheduled_write();
                    }
                }),
            );
        }
    }

    /// `DoScheduledWrite()`: asks the serializer for the data, and writes it now.
    /// Does nothing if no serializer is kept.
    ///
    /// The serializer is asked with no borrow of this writer held, so that it
    /// can call [`SeedFileWriter::register_on_next_write_callbacks`].
    pub fn do_scheduled_write(&self) {
        let serializer = self.0.serializer.borrow().as_ref().and_then(Weak::upgrade);
        let Some(serializer) = serializer else {
            self.clear_pending_write();
            return;
        };
        let producer = serializer.get_serialized_data_producer_for_background_sequence(self);
        // As in C++, the pending write is cleared and the before-write callback
        // runs here, but the write itself runs on the file queue, and the
        // after-write callback runs with its result.
        let before = self.0.before_next_write.borrow_mut().take();
        let after = self.0.after_next_write.borrow_mut().take();
        self.clear_pending_write();
        if let Some(before) = before {
            before();
        }
        let writer = self.clone();
        self.0
            .queue
            .post(move || writer.write_produced_data(producer, after));
    }

    /// `RegisterOnNextWriteCallbacks()`: `before` runs before the next write,
    /// and `after` runs with whether the write succeeded. Each call replaces
    /// the callbacks.
    pub fn register_on_next_write_callbacks(
        &self,
        before: Option<BeforeWrite>,
        after: Option<AfterWrite>,
    ) {
        *self.0.before_next_write.borrow_mut() = before;
        *self.0.after_next_write.borrow_mut() = after;
    }

    /// `WriteNow()`: writes `data` now.
    pub fn write_now(&self, data: Vec<u8>) {
        self.write_now_with_producer(Box::new(move || Some(data)));
    }

    /// `WriteNowWithBackgroundDataProducer()`. Clears the pending write, then
    /// takes the callbacks of this write, runs `before`, makes the data, and
    /// writes it atomically. `after` runs with the result unless the producer
    /// gave no data.
    pub fn write_now_with_producer(&self, producer: DataProducer) {
        let before = self.0.before_next_write.borrow_mut().take();
        let after = self.0.after_next_write.borrow_mut().take();
        self.clear_pending_write();
        if let Some(before) = before {
            before();
        }
        self.write_produced_data(producer, after);
    }

    /// Runs `producer` and writes its data, then runs `after` with whether the
    /// write succeeded. Does nothing if the producer returns no data.
    fn write_produced_data(&self, producer: DataProducer, after: Option<AfterWrite>) {
        let Some(data) = producer() else {
            return;
        };
        self.0.previous_data_size.set(data.len());
        let success = write_file_atomically(&self.0.path, &data);
        if let Some(after) = after {
            after(success);
        }
    }

    /// `ClearPendingWrite()`: stops the timer and forgets the serializer.
    pub fn clear_pending_write(&self) {
        self.timer().stop();
        *self.0.serializer.borrow_mut() = None;
    }
}

/// `ImportantFileWriter::WriteFileAtomically()`: writes `data` to a temporary
/// file with a unique name, created with mode 0600, and renames it over
/// `path`. Returns whether that worked. The temporary file is removed on
/// failure.
pub fn write_file_atomically(path: &Path, data: &[u8]) -> bool {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let file_name = match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => return false,
    };
    let temporary = path.with_file_name(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options
        .open(&temporary)
        .and_then(|mut file| file.write_all(data));
    if written.is_err() || std::fs::rename(&temporary, path).is_err() {
        let _ = std::fs::remove_file(&temporary);
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_now_writes_the_file_and_reports_success() {
        let dir = std::env::temp_dir().join(format!("seed-writer-now-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f");
        let writer =
            SeedFileWriter::new(path.clone(), TaskQueue::default(), TimeDelta::from_secs(1));
        let result = Rc::new(Cell::new(None));
        let sink = result.clone();
        writer.register_on_next_write_callbacks(None, Some(Box::new(move |ok| sink.set(Some(ok)))));
        writer.write_now(b"abc".to_vec());
        assert_eq!(result.get(), Some(true));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "abc");
        assert_eq!(writer.previous_data_size(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn producer_without_data_skips_the_write_and_the_callback() {
        let dir = std::env::temp_dir().join(format!("seed-writer-skip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f");
        let writer =
            SeedFileWriter::new(path.clone(), TaskQueue::default(), TimeDelta::from_secs(1));
        let called = Rc::new(Cell::new(false));
        let sink = called.clone();
        writer.register_on_next_write_callbacks(None, Some(Box::new(move |_| sink.set(true))));
        writer.write_now_with_producer(Box::new(|| None));
        assert!(!called.get());
        assert!(!path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
