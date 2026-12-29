// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/structured/lib/arena_persistent_proto.h`: a persistent
//! proto whose message lives in a protobuf arena.
//!
//! Rust has no protobuf arena, so the message is kept in the same way as in
//! [`super::persistent_proto::PersistentProto`]. The reads, writes and their
//! callbacks are the same. `ArenaPersistentProto::arena` is not ported.

use std::ops::Deref;
use std::path::PathBuf;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::wire::Message;

use super::persistent_proto_internal::{PersistentProtoInternal, ReadCallback, WriteCallback};

/// A persistent proto of type `T`. See the module documentation.
pub struct ArenaPersistentProto<T: Message> {
    internal: PersistentProtoInternal<T>,
}

impl<T: Message> ArenaPersistentProto<T> {
    /// Creates the proto, and starts reading `path` on `queue`. See
    /// [`super::persistent_proto::PersistentProto::new`].
    pub fn new(
        path: PathBuf,
        write_delay: TimeDelta,
        on_read: ReadCallback,
        on_write: WriteCallback,
        queue: TaskQueue,
    ) -> Self {
        Self {
            internal: PersistentProtoInternal::new(path, write_delay, on_read, on_write, queue),
        }
    }
}

impl<T: Message> Deref for ArenaPersistentProto<T> {
    type Target = PersistentProtoInternal<T>;

    fn deref(&self) -> &PersistentProtoInternal<T> {
        &self.internal
    }
}

impl<T: Message> Drop for ArenaPersistentProto<T> {
    /// `~ArenaPersistentProto()`: `DeallocProto()`.
    fn drop(&mut self) {
        self.internal.dealloc_proto();
    }
}
