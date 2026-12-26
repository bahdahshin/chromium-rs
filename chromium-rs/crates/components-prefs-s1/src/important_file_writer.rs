// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A stand-in for `base::ImportantFileWriter` (`base/files/important_file_writer.h`).
//!
//! That file is not in this slice, and `JsonPrefStore` needs it. This version
//! keeps the parts the store uses: a delayed write on a task queue, write
//! callbacks, and an atomic write through a temporary file. It runs on the
//! queue, not a background thread. It is not a port, and it is not counted in
//! PORTED.tsv. Replace it with the real port when that is ported.

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

/// The delay before a scheduled write happens. Chromium uses 10 seconds.
/// A callback that runs after a write, with whether it succeeded.
pub type AfterWriteCallback = Box<dyn FnOnce(bool)>;

pub const DEFAULT_COMMIT_INTERVAL: TimeDelta = TimeDelta::from_secs(10);

/// `ImportantFileWriter::BackgroundDataSerializer`. The producer is made on
/// the sequence, and returns the bytes to write.
pub trait BackgroundDataSerializer {
    fn get_serialized_data_producer_for_background_sequence(&self) -> Box<dyn FnOnce() -> String>;
}

struct Inner {
    path: PathBuf,
    task_queue: TaskQueue,
    commit_interval: TimeDelta,
    timer: Cell<Option<TaskId>>,
    serializer: RefCell<Option<Weak<dyn BackgroundDataSerializer>>>,
    before_next_write: RefCell<Option<Box<dyn FnOnce()>>>,
    after_next_write: RefCell<Option<AfterWriteCallback>>,
    previous_data_size: Cell<usize>,
}

/// Writes a file atomically after a delay.
#[derive(Clone)]
pub struct ImportantFileWriter(Rc<Inner>);

impl ImportantFileWriter {
    pub fn new(path: PathBuf, task_queue: TaskQueue) -> Self {
        Self(Rc::new(Inner {
            path,
            task_queue,
            commit_interval: DEFAULT_COMMIT_INTERVAL,
            timer: Cell::new(None),
            serializer: RefCell::new(None),
            before_next_write: RefCell::new(None),
            after_next_write: RefCell::new(None),
            previous_data_size: Cell::new(0),
        }))
    }

    pub fn path(&self) -> &Path {
        &self.0.path
    }

    /// Records the size of the data last read, which `ImportantFileWriter`
    /// uses for histograms.
    pub fn set_previous_data_size(&self, size: usize) {
        self.0.previous_data_size.set(size);
    }

    /// Whether a delayed write is waiting.
    pub fn has_pending_write(&self) -> bool {
        self.0
            .timer
            .get()
            .is_some_and(|id| self.0.task_queue.is_pending(id))
    }

    /// Schedules a write of the data that `serializer` gives. If a write is
    /// already waiting, the new serializer replaces the old one and the timer
    /// is not restarted.
    pub fn schedule_write_with_background_data_serializer(
        &self,
        serializer: Weak<dyn BackgroundDataSerializer>,
    ) {
        *self.0.serializer.borrow_mut() = Some(serializer);
        if !self.has_pending_write() {
            let inner = Rc::downgrade(&self.0);
            let id = self
                .0
                .task_queue
                .post_delayed(self.0.commit_interval, move || {
                    if let Some(inner) = inner.upgrade() {
                        ImportantFileWriter(inner).do_scheduled_write();
                    }
                });
            self.0.timer.set(Some(id));
        }
    }

    /// Writes now, if a write is waiting.
    pub fn do_scheduled_write(&self) {
        let serializer = self.0.serializer.borrow().as_ref().and_then(Weak::upgrade);
        self.clear_pending_write();
        let Some(serializer) = serializer else {
            return;
        };
        let producer = serializer.get_serialized_data_producer_for_background_sequence();
        self.write_now_with_producer(producer);
    }

    /// Registers callbacks for the next write only: `before` runs before the
    /// write, and `after` runs with whether it succeeded.
    pub fn register_on_next_write_callbacks(
        &self,
        before: Option<Box<dyn FnOnce()>>,
        after: Option<AfterWriteCallback>,
    ) {
        *self.0.before_next_write.borrow_mut() = before;
        *self.0.after_next_write.borrow_mut() = after;
    }

    /// Writes `data` now.
    pub fn write_now(&self, data: String) {
        self.write_now_with_producer(Box::new(move || data));
    }

    /// Writes the data that `producer` makes, running the next-write callbacks.
    pub fn write_now_with_producer(&self, producer: Box<dyn FnOnce() -> String>) {
        let before = self.0.before_next_write.borrow_mut().take();
        if let Some(before) = before {
            before();
        }
        let data = producer();
        self.0.previous_data_size.set(data.len());
        let success = write_file_atomically(&self.0.path, data.as_bytes());
        let after = self.0.after_next_write.borrow_mut().take();
        if let Some(after) = after {
            after(success);
        }
    }

    /// Cancels the waiting write, if any.
    pub fn clear_pending_write(&self) {
        if let Some(id) = self.0.timer.take() {
            self.0.task_queue.cancel(id);
        }
        *self.0.serializer.borrow_mut() = None;
    }
}

/// Writes `data` through a temporary file, so that the file is never half
/// written. Returns whether it worked.
pub fn write_file_atomically(path: &Path, data: &[u8]) -> bool {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    std::fs::write(&temporary, data).is_ok() && std::fs::rename(&temporary, path).is_ok()
}

/// If `path` is missing, moves the newest `<name>*.tmp` file in its directory
/// to `path`, as a crash may leave one. Returns whether a file was restored.
pub fn restore_missing_file_if_needed(path: &Path) -> bool {
    if path.exists() {
        return false;
    }
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    let prefix = name.to_string_lossy().into_owned();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let newest = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            let file_name = entry.file_name().to_string_lossy().into_owned();
            file_name.starts_with(&prefix) && file_name.ends_with(".tmp")
        })
        .max_by_key(|entry| entry.metadata().and_then(|m| m.modified()).ok());
    match newest {
        Some(entry) => std::fs::rename(entry.path(), path).is_ok(),
        None => false,
    }
}
