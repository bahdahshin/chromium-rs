// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capabilities/in_memory_video_decode_stats_db_impl.{h,cc}`.
//!
//! The C++ class posts each callback to the current task runner
//! (`BindPostTaskToCurrentDefault`). This port posts them to the task queue
//! given to [`InMemoryVideoDecodeStatsDBImpl::new`].

use std::collections::BTreeMap;

use chromium_base::task::TaskQueue;

use crate::video_decode_stats_db::{
    AppendDecodeStatsCb, DecodeStatsEntry, GetDecodeStatsCb, InitializeCb, VideoDecodeStatsDB,
    VideoDescKey,
};

/// `media::InMemoryVideoDecodeStatsDBImpl`.
pub struct InMemoryVideoDecodeStatsDBImpl {
    queue: TaskQueue,
    /// Whether initialization is completed.
    db_init: bool,
    /// The in-memory DB, mapping the serialized keys to the entries.
    in_memory_db: BTreeMap<String, DecodeStatsEntry>,
}

impl InMemoryVideoDecodeStatsDBImpl {
    /// `InMemoryVideoDecodeStatsDBImpl::InMemoryVideoDecodeStatsDBImpl`. The
    /// calls and the callbacks run on `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            db_init: false,
            in_memory_db: BTreeMap::new(),
        }
    }
}

impl VideoDecodeStatsDB for InMemoryVideoDecodeStatsDBImpl {
    fn initialize(&mut self, init_cb: InitializeCb) {
        debug_assert!(!self.db_init);
        self.db_init = true;
        // Bind to avoid reentrancy.
        self.queue.post(move || init_cb(true));
    }

    fn append_decode_stats(
        &mut self,
        key: &VideoDescKey,
        entry: &DecodeStatsEntry,
        append_done_cb: AppendDecodeStatsCb,
    ) {
        debug_assert!(self.db_init);
        match self.in_memory_db.get_mut(&key.serialize()) {
            // Just add the new stats to the local copy.
            Some(existing) => *existing += entry,
            // These are the first stats for this key.
            None => {
                self.in_memory_db.insert(key.serialize(), *entry);
            }
        }
        // Bind to avoid reentrancy.
        self.queue.post(move || append_done_cb(true));
    }

    fn get_decode_stats(&mut self, key: &VideoDescKey, get_stats_cb: GetDecodeStatsCb) {
        debug_assert!(self.db_init);
        // With no data, an empty entry is returned.
        let entry = self
            .in_memory_db
            .get(&key.serialize())
            .copied()
            .unwrap_or_default();
        // Bind to avoid reentrancy.
        self.queue.post(move || get_stats_cb(true, Some(entry)));
    }

    fn clear_stats(&mut self, clear_done_cb: Box<dyn FnOnce()>) {
        // Unreachable in practice: users cannot clear the history of a
        // guest or incognito account. If that changes, only the in-memory DB is
        // wiped.
        self.in_memory_db.clear();
        // Bind to avoid reentrancy.
        self.queue.post(clear_done_cb);
    }
}
