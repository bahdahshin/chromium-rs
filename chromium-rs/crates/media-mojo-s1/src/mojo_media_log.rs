// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/services/mojo_media_log.h` and `.cc`.
//!
//! `MojoMediaLog` is a media log that passes each record on to a
//! `media.mojom.MediaLog` remote. The C++ class keeps a `mojo::Remote` and uses
//! it only on its task runner. A Rust `Remote` is single-threaded and is not
//! `Send`, while a `MediaLogBackend` must be `Send`. The remote is therefore
//! held by a sink that the caller supplies. The sink must be `Send`, and it runs
//! only on the thread that made the `MojoMediaLog`, which plays the role of the
//! C++ task runner.

use std::sync::{Arc, Mutex, Weak};
use std::thread::{self, ThreadId};

use chromium_base::task::RemotePoster;
use media_base_s4::media_log_record::MediaLogRecord;
use media_base_s6::media_log::{MediaLog, MediaLogBackend};

/// The function that forwards one record to the `media.mojom.MediaLog` remote.
/// It runs only on the sequence of the log's task queue.
pub type MediaLogSink = Box<dyn FnMut(MediaLogRecord) + Send>;

/// The backend that writes records to the mojom `MediaLog` remote.
///
/// Records that arrive on the owning sequence are sent at once. Records from
/// other threads are posted to that sequence, and they are dropped if the log
/// was destroyed before they run (the C++ `WeakPtr`).
pub struct MojoMediaLog {
    /// The forwarding function, held weakly by the posted tasks.
    sink: Arc<Mutex<MediaLogSink>>,
    /// Posts tasks to the sequence of the log.
    task_runner: RemotePoster,
    /// The thread of the sequence, where the sink may be called directly.
    owner: ThreadId,
}

impl MojoMediaLog {
    /// `MojoMediaLog(remote_media_log, task_runner)`. Call this on the thread
    /// of `task_runner`, because that is the sequence that the sink runs on.
    pub fn new(sink: MediaLogSink, task_runner: RemotePoster) -> Self {
        Self {
            sink: Arc::new(Mutex::new(sink)),
            task_runner,
            owner: thread::current().id(),
        }
    }

    /// The C++ `MojoMediaLog::AddLogRecordLocked`. It may be called from any
    /// thread.
    fn add_log_record_locked_impl(&self, event: MediaLogRecord) {
        // Send at once when the caller is already on the log's sequence. Else
        // post the record, so the sink runs on that sequence.
        if thread::current().id() == self.owner {
            let mut sink = lock(&self.sink);
            (*sink)(event);
            return;
        }

        // From other threads, the record is posted.
        let weak: Weak<Mutex<MediaLogSink>> = Arc::downgrade(&self.sink);
        let posted = self.task_runner.post(move || {
            if let Some(sink) = weak.upgrade() {
                let mut sink = lock(&sink);
                (*sink)(event);
            }
        });
        // A queue that has gone away drops the task, as the C++ does when its
        // sequence is shut down.
        let _ = posted;
    }
}

/// Takes the lock. A poisoned lock still holds the sink, which stays usable.
fn lock(sink: &Mutex<MediaLogSink>) -> std::sync::MutexGuard<'_, MediaLogSink> {
    match sink.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

impl MediaLogBackend for MojoMediaLog {
    /// `MojoMediaLog::AddLogRecordLocked`.
    fn add_log_record_locked(&mut self, record: MediaLogRecord) {
        self.add_log_record_locked_impl(record);
    }
}

/// Makes a root `MediaLog` whose records go to the mojom remote through `sink`.
/// This is the C++ `MojoMediaLog` used as a `MediaLog`.
pub fn make_mojo_media_log(sink: MediaLogSink, task_runner: RemotePoster) -> MediaLog {
    MediaLog::with_backend(Box::new(MojoMediaLog::new(sink, task_runner)))
}
