// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/structured/lib/persistent_proto_internal.{h,cc}`: the
//! implementation of a proto that is kept on disk.
//!
//! The C++ class reads its file on a background sequence and writes it with
//! `base::ImportantFileWriter`. Here everything runs on one [`TaskQueue`], which
//! plays both roles: a read is a posted task whose reply is posted back, as with
//! `PostTaskAndReplyWithResult`, and a write is a delayed task.
//!
//! The write delay is kept here, because the `ImportantFileWriter` stand-in in
//! `components-prefs-s1` always waits ten seconds. The atomic file write is that
//! crate's `write_file_atomically`.
//!
//! The proto is stored in the object from its construction. [`get`] returns
//! `None` until the read has completed, as the C++ `proto_` pointer is null
//! until then.
//!
//! [`get`]: PersistentProtoInternal::get

use std::cell::{Ref, RefCell, RefMut};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_proto::wire::Message;
use components_prefs_s1::important_file_writer::write_file_atomically;

/// The result of reading a backing file from disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadStatus {
    Ok = 0,
    Missing = 1,
    ReadError = 2,
    ParseError = 3,
}

/// The result of writing a backing file to disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteStatus {
    Ok = 0,
    WriteError = 1,
    SerializationError = 2,
}

/// `PersistentProtoInternal::ReadCallback`: run once, when the read is done.
pub type ReadCallback = Box<dyn FnOnce(ReadStatus)>;

/// `PersistentProtoInternal::WriteCallback`: run each time a write has
/// completed.
pub type WriteCallback = Rc<dyn Fn(WriteStatus)>;

/// The name that `ImportantFileWriter` is given for its histograms.
pub const IMPORTANT_FILE_TAG: &str = "StructuredMetricsPersistentProto";

/// The state of the proto, shared with the tasks that are posted for it.
struct Core<T: Message> {
    /// The proto. It is only read through [`PersistentProtoInternal::get`]
    /// once `proto_ready` is set.
    proto: T,
    /// Whether the read has completed, so that the proto is visible. This is
    /// the C++ `proto_ != nullptr`.
    proto_ready: bool,
    /// The file that the proto is read from and written to.
    path: PathBuf,
    /// The delay before a queued write is done. Kept when the path changes.
    commit_interval: TimeDelta,
    /// Where the reads, writes and deletes are posted, and where the replies
    /// are posted back to.
    queue: TaskQueue,
    /// The delayed write that is waiting, if any.
    timer: Option<TaskId>,
    /// Whether the proto is cleared once it has been read.
    purge_after_reading: bool,
    /// Run after each write.
    on_write: WriteCallback,
    /// Whether the path is being updated. A write cannot be queued meanwhile.
    updating_path: bool,
    /// The serialized proto that is waiting to be written. It is kept until
    /// the write has completed, as in the C++.
    write_buffer: Vec<u8>,
}

/// The implementation of a persistent proto of type `T`. The typed wrappers,
/// [`super::persistent_proto::PersistentProto`] and
/// [`super::arena_persistent_proto::ArenaPersistentProto`], use it.
pub struct PersistentProtoInternal<T: Message> {
    core: Rc<RefCell<Core<T>>>,
}

impl<T: Message> PersistentProtoInternal<T> {
    /// Creates the proto for `path`. The file is read on `queue`, and `on_read`
    /// runs once that is done. Writes are delayed by `write_delay`.
    pub fn new(
        path: PathBuf,
        write_delay: TimeDelta,
        on_read: ReadCallback,
        on_write: WriteCallback,
        queue: TaskQueue,
    ) -> Self {
        let core = Rc::new(RefCell::new(Core {
            proto: T::default(),
            proto_ready: false,
            path: path.clone(),
            commit_interval: write_delay,
            queue,
            timer: None,
            purge_after_reading: false,
            on_write,
            updating_path: false,
            write_buffer: Vec::new(),
        }));
        post_read(&core, path, on_read);
        Self { core }
    }

    /// Returns the proto, or `None` until the read has completed.
    pub fn get(&self) -> Option<Ref<'_, T>> {
        let core = self.core.borrow();
        if core.proto_ready {
            Some(Ref::map(core, |core| &core.proto))
        } else {
            None
        }
    }

    /// Returns the proto for changes, or `None` until the read has completed.
    /// Takes `&self`, as the state is in a `RefCell`.
    pub fn get_mut(&self) -> Option<RefMut<'_, T>> {
        let core = self.core.borrow_mut();
        if core.proto_ready {
            Some(RefMut::map(core, |core| &mut core.proto))
        } else {
            None
        }
    }

    /// Queues a write. The write is done after the write delay, and several
    /// queued writes make one write.
    ///
    /// # Panics
    ///
    /// Panics if the read has not completed. The caller must wait for `on_read`.
    pub fn queue_write(&self) {
        queue_write(&self.core);
    }

    /// Clears the proto and deletes its file. If the read has not completed,
    /// the proto is cleared once it has.
    pub fn purge(&self) {
        purge(&self.core);
    }

    /// Whether the proto is ready, as `has_value()`. The C++ `explicit operator
    /// bool` returns the same.
    pub fn has_value(&self) -> bool {
        self.core.borrow().proto_ready
    }

    /// The file that the proto is kept in.
    pub fn path(&self) -> PathBuf {
        self.core.borrow().path.clone()
    }

    /// Returns the serialized data to write. This is
    /// `PersistentProtoInternal::SerializeData`, and it is always `Some`, as in
    /// the C++.
    pub fn serialize_data(&self) -> Option<Vec<u8>> {
        Some(self.core.borrow().write_buffer.clone())
    }

    /// Schedules a write now, and does it at once. Only for tests.
    ///
    /// # Panics
    ///
    /// Panics if the read has not completed.
    pub fn start_write_for_testing(&self) {
        serialize_proto_for_write(&self.core);
        schedule_write(&self.core);
        do_scheduled_write(&self.core);
    }

    /// Moves the proto to another file. The contents of `path` are merged into
    /// the proto: optional fields are overwritten and repeated fields are
    /// appended. `on_read` runs once the read of `path` is done. If
    /// `remove_existing` is set, the old file is deleted.
    pub fn update_path(&self, path: PathBuf, on_read: ReadCallback, remove_existing: bool) {
        self.core.borrow_mut().updating_path = true;

        // Clean up the state of the current file.
        flush_queued_writes(&self.core);

        // Deleting the old file is posted before the read of the new one.
        if remove_existing {
            let (queue, old_path) = {
                let core = self.core.borrow();
                (core.queue.clone(), core.path.clone())
            };
            queue.post(move || remove_file(&old_path));
        }

        self.core.borrow_mut().path = path.clone();
        post_read(&self.core, path, on_read);

        self.core.borrow_mut().updating_path = false;

        // Write the proto to the new path, unless it is empty. The write
        // happens only when it holds data, so that no empty file is created.
        let has_data = {
            let core = self.core.borrow();
            core.proto_ready && !core.proto.encode().is_empty()
        };
        if has_data {
            queue_write(&self.core);
        }
    }

    /// Clears the proto, as `DeallocProto()` does on destruction. Flushes a
    /// queued write first. The proto is not ready afterwards.
    pub(crate) fn dealloc_proto(&self) {
        flush_queued_writes(&self.core);
        self.core.borrow_mut().proto_ready = false;
    }
}

/// Reads `path` on the queue, and posts `on_read` back to the queue with the
/// result. The reply is skipped if the proto has been dropped.
fn post_read<T: Message>(core: &Rc<RefCell<Core<T>>>, path: PathBuf, on_read: ReadCallback) {
    let (queue, weak) = {
        let state = core.borrow();
        (state.queue.clone(), Rc::downgrade(core))
    };
    let reply_queue = queue.clone();
    queue.post(move || {
        let result = read_file(&path);
        reply_queue.post(move || {
            if let Some(core) = weak.upgrade() {
                on_read_complete(&core, on_read, result);
            }
        });
    });
}

/// Reads the file at `path`. Returns its bytes, or the reason it could not be
/// read.
fn read_file(path: &Path) -> Result<Vec<u8>, ReadStatus> {
    if !path.exists() {
        return Err(ReadStatus::Missing);
    }
    std::fs::read(path).map_err(|_| ReadStatus::ReadError)
}

/// The end of a read: merges the bytes into the proto and runs `callback`.
fn on_read_complete<T: Message>(
    core: &Rc<RefCell<Core<T>>>,
    callback: ReadCallback,
    read: Result<Vec<u8>, ReadStatus>,
) {
    let status = match read {
        Ok(bytes) => {
            let mut state = core.borrow_mut();
            // The proto is visible from now on.
            state.proto_ready = true;
            // The bytes are merged into the proto, keeping its content, as
            // MergeFromString does.
            match state.proto.merge_partial(&bytes) {
                Ok(()) => ReadStatus::Ok,
                Err(_) => ReadStatus::ParseError,
            }
        }
        Err(status) => {
            core.borrow_mut().proto_ready = true;
            status
        }
    };

    // A file that does not parse is written again, empty. The C++ writes here
    // and again below, which is kept.
    if status == ReadStatus::ParseError {
        queue_write(core);
    }

    // Overwrite unreadable or corrupted files with an empty proto, but do not
    // create a file for one that is missing.
    if status != ReadStatus::Ok && status != ReadStatus::Missing {
        queue_write(core);
    }

    let purge_after_reading = std::mem::take(&mut core.borrow_mut().purge_after_reading);
    if purge_after_reading {
        purge(core);
    }

    callback(status);
}

/// `QueueWrite()`: serializes the proto and schedules its write.
fn queue_write<T: Message>(core: &Rc<RefCell<Core<T>>>) {
    // While the path is being updated a write is not queued.
    if core.borrow().updating_path {
        return;
    }

    // The proto is read first. The caller must wait for `on_read`.
    assert!(
        core.borrow().proto_ready,
        "queue_write called before the read completed"
    );

    serialize_proto_for_write(core);
    schedule_write(core);
}

/// `SerializeProtoForWrite()`: copies the proto into the write buffer. The
/// buffer is kept while a write is in progress, so nothing is copied then.
fn serialize_proto_for_write<T: Message>(core: &Rc<RefCell<Core<T>>>) {
    let result = {
        let mut state = core.borrow_mut();
        if !state.write_buffer.is_empty() {
            return;
        }
        if state.proto.is_initialized() {
            state.write_buffer = state.proto.encode();
            Ok(())
        } else {
            state.write_buffer.clear();
            Err(())
        }
    };
    if result.is_err() {
        on_write_complete(core, WriteStatus::SerializationError);
    }
}

/// `ImportantFileWriter::ScheduleWrite`: a write is done after the delay, unless
/// one is already waiting.
fn schedule_write<T: Message>(core: &Rc<RefCell<Core<T>>>) {
    let (queue, delay) = {
        let state = core.borrow();
        if has_pending_write(&state) {
            return;
        }
        (state.queue.clone(), state.commit_interval)
    };
    let weak = Rc::downgrade(core);
    let id = queue.post_delayed(delay, move || {
        if let Some(core) = weak.upgrade() {
            do_scheduled_write(&core);
        }
    });
    core.borrow_mut().timer = Some(id);
}

fn has_pending_write<T: Message>(state: &Core<T>) -> bool {
    state.timer.is_some_and(|id| state.queue.is_pending(id))
}

/// `ImportantFileWriter::DoScheduledWrite`: writes the serialized proto now.
/// The write completes in a posted task, as the C++ reply does.
fn do_scheduled_write<T: Message>(core: &Rc<RefCell<Core<T>>>) {
    let (path, data, queue) = {
        let mut state = core.borrow_mut();
        if let Some(id) = state.timer.take() {
            state.queue.cancel(id);
        }
        let data = state.write_buffer.clone();
        (state.path.clone(), data, state.queue.clone())
    };

    // The directory is made before the write, as the C++ `CreateDirectory`.
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(dir);
        }
    }
    let success = write_file_atomically(&path, &data);

    let weak = Rc::downgrade(core);
    queue.post(move || {
        if let Some(core) = weak.upgrade() {
            on_write_attempt(&core, success);
        }
    });
}

/// `OnWriteAttempt`: the write has finished. Clears the buffer and runs
/// `on_write`.
fn on_write_attempt<T: Message>(core: &Rc<RefCell<Core<T>>>, write_successful: bool) {
    core.borrow_mut().write_buffer.clear();
    if write_successful {
        on_write_complete(core, WriteStatus::Ok);
    } else {
        on_write_complete(core, WriteStatus::WriteError);
    }
}

/// `OnWriteComplete`: runs `on_write` with `status`. The callback is cloned
/// out first, so that it may use the proto.
fn on_write_complete<T: Message>(core: &Rc<RefCell<Core<T>>>, status: WriteStatus) {
    let on_write = core.borrow().on_write.clone();
    on_write(status);
}

/// `Purge()`: clears the proto and deletes the file. If the read has not
/// completed, this waits for it.
fn purge<T: Message>(core: &Rc<RefCell<Core<T>>>) {
    let ready = core.borrow().proto_ready;
    if ready {
        core.borrow_mut().proto = T::default();
        queue_file_delete(core);
    } else {
        core.borrow_mut().purge_after_reading = true;
    }
}

/// `QueueFileDelete()`: deletes the file on the queue.
fn queue_file_delete<T: Message>(core: &Rc<RefCell<Core<T>>>) {
    let (queue, path) = {
        let state = core.borrow();
        (state.queue.clone(), state.path.clone())
    };
    queue.post(move || remove_file(&path));
}

/// `base::DeleteFile` for one path. Errors are ignored, as in the C++.
fn remove_file(path: &Path) {
    if path.is_dir() {
        let _ = std::fs::remove_dir(path);
    } else {
        let _ = std::fs::remove_file(path);
    }
}

/// `FlushQueuedWrites()`: does the waiting write now, if there is one.
fn flush_queued_writes<T: Message>(core: &Rc<RefCell<Core<T>>>) {
    let pending = has_pending_write(&core.borrow());
    if pending {
        do_scheduled_write(core);
    }
}
