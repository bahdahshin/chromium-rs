// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/cross_origin_storage/cross_origin_storage_file_writer_impl.{h,cc}`.
//!
//! The staging writer is a `base::SequenceBound` in the C++. Here it lives in a
//! shared cell, and its calls run on the staging queue. The results are posted
//! to the UI queue, as `BindPostTaskToCurrentDefault` does. A writer whose
//! staging writer is `None` (the null `SequenceBound`) does nothing, as in the
//! C++.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::DataPipeConsumer;
use chromium_mojom::third_party::blink::public::mojom::file_system_access::file_system_access_error::{
    FileSystemAccessError, FileSystemAccessStatus,
};
use chromium_mojom::third_party::blink::public::mojom::file_system_access::file_system_access_file_writer::FileSystemAccessFileWriter;
use content_browser_s1::cross_origin_storage_types::{
    CrossOriginStorageAccessSpec, CrossOriginStorageHash, CrossOriginStorageStatus,
};
use content_public_s6::cross_origin_storage_staging_writer::{
    CancellationFlag, CrossOriginStorageStagingWriter, OsStagingFile, StagingWriterResult,
};
use url_s3::origin::Origin;

use super::registry::CrossOriginStorageRegistry;
use crate::file_system_access::file_system_access_error;

/// The staging writer and the queue it runs on. Shared, because the calls on
/// the queue outlive the call that makes them.
pub struct StagingHandle {
    /// `None` when the staging file could not be created.
    pub writer: Rc<RefCell<Option<CrossOriginStorageStagingWriter<OsStagingFile>>>>,
    /// The sequence of the staging writer.
    pub queue: Rc<TaskQueue>,
}

/// The write callback of the mojom: `(result, bytes_written)`.
type WriteCallback = Box<dyn FnOnce(FileSystemAccessError, u64)>;
/// The truncate, close and abort callbacks of the mojom.
type StatusCallback = Box<dyn FnOnce(FileSystemAccessError)>;

/// `FileSystemAccessFileWriter` for Cross-Origin Storage: streams bytes into a
/// quarantine file, and commits it to the registry on `Close()`.
pub struct CrossOriginStorageFileWriterImpl {
    weak_self: Weak<CrossOriginStorageFileWriterImpl>,
    registry: Weak<CrossOriginStorageRegistry>,
    hash: CrossOriginStorageHash,
    origin: Origin,
    access_spec: CrossOriginStorageAccessSpec,
    on_write_committed: RefCell<Option<Box<dyn FnOnce()>>>,
    staging: Option<StagingHandle>,
    ui_queue: Rc<TaskQueue>,
    // State for an active `Write()` or `Truncate()` operation.
    active_write_callback: RefCell<Option<WriteCallback>>,
    active_truncate_callback: RefCell<Option<StatusCallback>>,
    cancelled: CancellationFlag,
    closed_or_aborted: Cell<bool>,
}

/// `fsa_status` of a failed staging operation.
fn failure_status(status: CrossOriginStorageStatus) -> FileSystemAccessStatus {
    if status == CrossOriginStorageStatus::QuotaExceeded {
        FileSystemAccessStatus::kQuotaExceededError
    } else {
        FileSystemAccessStatus::kOperationFailed
    }
}

impl CrossOriginStorageFileWriterImpl {
    /// `CrossOriginStorageFileWriterImpl(registry, hash, origin, access_spec,
    /// staging_writer, on_write_committed)`.
    pub fn new(
        registry: Weak<CrossOriginStorageRegistry>,
        hash: CrossOriginStorageHash,
        origin: Origin,
        access_spec: CrossOriginStorageAccessSpec,
        staging: Option<StagingHandle>,
        ui_queue: Rc<TaskQueue>,
        on_write_committed: Option<Box<dyn FnOnce()>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            registry,
            hash,
            origin,
            access_spec,
            on_write_committed: RefCell::new(on_write_committed),
            staging,
            ui_queue,
            active_write_callback: RefCell::new(None),
            active_truncate_callback: RefCell::new(None),
            cancelled: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            closed_or_aborted: Cell::new(false),
        })
    }

    /// `has_pending_operation()`.
    fn has_pending_operation(&self) -> bool {
        self.active_write_callback.borrow().is_some()
            || self.active_truncate_callback.borrow().is_some()
    }

    /// `OnWriteStreamFinished(status, bytes_written)`.
    fn on_write_stream_finished(&self, status: CrossOriginStorageStatus, bytes_written: u64) {
        if self.closed_or_aborted.get() || self.active_write_callback.borrow().is_none() {
            return;
        }
        let Some(callback) = self.active_write_callback.borrow_mut().take() else {
            return;
        };
        if status != CrossOriginStorageStatus::Success {
            self.closed_or_aborted.set(true);
            callback(
                file_system_access_error::from_status(failure_status(status), ""),
                0,
            );
            return;
        }
        callback(file_system_access_error::ok(), bytes_written);
    }

    /// `OnTruncateFinished(status)`.
    fn on_truncate_finished(&self, status: CrossOriginStorageStatus) {
        if self.closed_or_aborted.get() || self.active_truncate_callback.borrow().is_none() {
            return;
        }
        let Some(callback) = self.active_truncate_callback.borrow_mut().take() else {
            return;
        };
        if status != CrossOriginStorageStatus::Success {
            self.closed_or_aborted.set(true);
            callback(file_system_access_error::from_status(
                failure_status(status),
                "",
            ));
            return;
        }
        callback(file_system_access_error::ok());
    }

    /// `OnStagingFinished(callback, result)`.
    fn on_staging_finished(&self, callback: StatusCallback, result: StagingWriterResult) {
        let registry = self.registry.upgrade();
        if result.status != CrossOriginStorageStatus::Success || registry.is_none() {
            callback(file_system_access_error::from_status(
                failure_status(result.status),
                "Failed to finalize staging file.",
            ));
            return;
        }
        let Some(registry) = registry else {
            return;
        };
        let weak = self.weak_self.clone();
        let on_write_committed = self.on_write_committed.borrow_mut().take();
        registry.commit(
            self.hash.clone(),
            self.origin.clone(),
            self.access_spec.clone(),
            result,
            Box::new(move |status| on_committed(weak, on_write_committed, callback, status)),
        );
    }

    /// Runs `task` on the staging queue with the staging writer, if there is one.
    fn with_staging(
        &self,
        task: impl FnOnce(&mut CrossOriginStorageStagingWriter<OsStagingFile>) + 'static,
    ) {
        let Some(staging) = self.staging.as_ref() else {
            return;
        };
        let writer = Rc::clone(&staging.writer);
        staging.queue.post(move || {
            if let Some(writer) = writer.borrow_mut().as_mut() {
                task(writer);
            }
        });
    }
}

/// `OnCommitted(self, on_write_committed, callback, status)`, a static function
/// of the C++.
fn on_committed(
    weak: Weak<CrossOriginStorageFileWriterImpl>,
    on_write_committed: Option<Box<dyn FnOnce()>>,
    callback: StatusCallback,
    status: CrossOriginStorageStatus,
) {
    if status == CrossOriginStorageStatus::Success {
        if let Some(on_write_committed) = on_write_committed {
            on_write_committed();
        }
    }
    if weak.upgrade().is_none() {
        return;
    }
    match status {
        CrossOriginStorageStatus::Success => callback(file_system_access_error::ok()),
        CrossOriginStorageStatus::DataError => callback(file_system_access_error::from_status(
            FileSystemAccessStatus::kDataError,
            "The written bytes do not match the declared cryptographic hash.",
        )),
        CrossOriginStorageStatus::QuotaExceeded => callback(file_system_access_error::from_status(
            FileSystemAccessStatus::kQuotaExceededError,
            "Cross-Origin Storage quota exceeded.",
        )),
        CrossOriginStorageStatus::NotFound
        | CrossOriginStorageStatus::InvalidArgument
        | CrossOriginStorageStatus::OperationFailed
        | CrossOriginStorageStatus::OperationAborted => {
            callback(file_system_access_error::from_status(
                FileSystemAccessStatus::kOperationFailed,
                "Failed to commit Cross-Origin Storage resource.",
            ))
        }
    }
}

impl Drop for CrossOriginStorageFileWriterImpl {
    /// `~CrossOriginStorageFileWriterImpl()`: cancels the staging work.
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl FileSystemAccessFileWriter for CrossOriginStorageFileWriterImpl {
    /// `Write(offset, stream, callback)`.
    fn write(&self, offset: u64, stream: DataPipeConsumer, callback: WriteCallback) {
        if self.closed_or_aborted.get() || self.has_pending_operation() {
            callback(
                file_system_access_error::from_status(
                    FileSystemAccessStatus::kInvalidState,
                    "Writer is closed or busy.",
                ),
                0,
            );
            return;
        }
        *self.active_write_callback.borrow_mut() = Some(callback);
        let weak = self.weak_self.clone();
        let ui = Rc::clone(&self.ui_queue);
        let cancelled = Arc::clone(&self.cancelled);
        self.with_staging(move |writer| {
            let done: Box<dyn FnOnce(CrossOriginStorageStatus, u64)> =
                Box::new(move |status, bytes_written| {
                    ui.post(move || {
                        if let Some(me) = weak.upgrade() {
                            me.on_write_stream_finished(status, bytes_written);
                        }
                    });
                });
            writer.write_stream(offset, stream, Some(cancelled), done);
        });
    }

    /// `Truncate(length, callback)`.
    fn truncate(&self, length: u64, callback: StatusCallback) {
        if self.closed_or_aborted.get() || self.has_pending_operation() {
            callback(file_system_access_error::from_status(
                FileSystemAccessStatus::kInvalidState,
                "Writer is closed or busy.",
            ));
            return;
        }
        *self.active_truncate_callback.borrow_mut() = Some(callback);
        let Some(staging) = self.staging.as_ref() else {
            return;
        };
        let writer = Rc::clone(&staging.writer);
        let ui = Rc::clone(&self.ui_queue);
        let weak = self.weak_self.clone();
        staging.queue.post(move || {
            let status = match writer.borrow_mut().as_mut() {
                Some(writer) => writer.truncate(length),
                None => return,
            };
            ui.post(move || {
                if let Some(me) = weak.upgrade() {
                    me.on_truncate_finished(status);
                }
            });
        });
    }

    /// `Close(callback)`: finishes the staging file and commits it.
    fn close(&self, callback: StatusCallback) {
        if self.closed_or_aborted.get() || self.has_pending_operation() {
            callback(file_system_access_error::from_status(
                FileSystemAccessStatus::kInvalidState,
                "Writer is already closed or has a pending operation.",
            ));
            return;
        }
        self.closed_or_aborted.set(true);
        let Some(staging) = self.staging.as_ref() else {
            return;
        };
        let writer = Rc::clone(&staging.writer);
        let cancelled = Arc::clone(&self.cancelled);
        let ui = Rc::clone(&self.ui_queue);
        let weak = self.weak_self.clone();
        staging.queue.post(move || {
            let result = match writer.borrow_mut().as_mut() {
                Some(writer) => writer.finish(Some(cancelled)),
                None => return,
            };
            ui.post(move || {
                if let Some(me) = weak.upgrade() {
                    me.on_staging_finished(callback, result);
                }
            });
        });
    }

    /// `Abort(callback)`.
    fn abort(&self, callback: StatusCallback) {
        if self.closed_or_aborted.get() {
            callback(file_system_access_error::from_status(
                FileSystemAccessStatus::kInvalidState,
                "An attempt was made to abort an already closed or aborted writer.",
            ));
            return;
        }
        self.closed_or_aborted.set(true);
        self.cancelled.store(true, Ordering::Relaxed);
        // The borrows end before the callbacks run: a callback may call back
        // into this writer.
        let write_callback = self.active_write_callback.borrow_mut().take();
        if let Some(write_callback) = write_callback {
            write_callback(
                file_system_access_error::from_status(
                    FileSystemAccessStatus::kOperationAborted,
                    "",
                ),
                0,
            );
        }
        let truncate_callback = self.active_truncate_callback.borrow_mut().take();
        if let Some(truncate_callback) = truncate_callback {
            truncate_callback(file_system_access_error::from_status(
                FileSystemAccessStatus::kOperationAborted,
                "",
            ));
        }
        let Some(staging) = self.staging.as_ref() else {
            return;
        };
        let writer = Rc::clone(&staging.writer);
        let ui = Rc::clone(&self.ui_queue);
        staging.queue.post(move || {
            if let Some(writer) = writer.borrow_mut().as_mut() {
                writer.discard();
            }
            ui.post(move || callback(file_system_access_error::ok()));
        });
    }
}
