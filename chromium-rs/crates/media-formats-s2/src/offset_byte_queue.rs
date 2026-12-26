// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/formats/common/offset_byte_queue.h` and `.cc`.

use crate::byte_queue::{ByteQueue, ExpectChecked};

/// `media::OffsetByteQueue`: a `ByteQueue` whose bytes have stream offsets.
/// The first byte of the queue has the offset `head()`.
#[derive(Debug, Default)]
pub struct OffsetByteQueue {
    queue: ByteQueue,
    head: i64,
}

impl OffsetByteQueue {
    /// `OffsetByteQueue()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Reset()`: empties the queue, and the offset starts at zero again.
    pub fn reset(&mut self) {
        self.queue.reset();
        self.head = 0;
    }

    /// `Push(buf)`: appends `buf`. Returns false when it cannot be stored.
    #[must_use]
    pub fn push(&mut self, buf: &[u8]) -> bool {
        self.queue.push(buf)
    }

    /// `Data()`: all bytes in the queue, or an empty slice.
    pub fn data(&self) -> &[u8] {
        self.queue.data()
    }

    /// `Pop(count)`: removes `count` bytes from the front, and moves `head` on.
    pub fn pop(&mut self, count: i32) {
        self.queue.pop(count);
        self.head += i64::from(count);
    }

    /// `DataAt(offset)`: the bytes from the stream offset `offset` to the end of
    /// the queue. Empty when the offset is outside the queue.
    pub fn data_at(&self, offset: i64) -> &[u8] {
        if offset < self.head() || offset >= self.tail() {
            return &[];
        }
        let index = usize::try_from(offset - self.head()).expect_checked("offset in queue");
        self.queue.data().get(index..).unwrap_or(&[])
    }

    /// `Trim(max_offset)`: drops the bytes before `max_offset`. Returns false
    /// when `max_offset` is past the end of the queue, and then the whole queue
    /// is dropped.
    #[must_use]
    pub fn trim(&mut self, max_offset: i64) -> bool {
        if max_offset < self.head {
            return true;
        }
        if max_offset > self.tail() {
            let len = i32::try_from(self.queue.data().len()).expect_checked("queue size");
            self.pop(len);
            return false;
        }
        let count = i32::try_from(max_offset - self.head).expect_checked("trim count");
        self.pop(count);
        true
    }

    /// `head()`: the stream offset of the first byte.
    pub fn head(&self) -> i64 {
        self.head
    }

    /// `tail()`: the stream offset after the last byte.
    pub fn tail(&self) -> i64 {
        self.head + i64::try_from(self.queue.data().len()).expect_checked("queue size")
    }
}
