// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/decoder_buffer_queue.h` and `.cc`: a FIFO of decoder
//! buffers that also tracks the duration of the buffers in order.

use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s5::decoder_buffer::DecoderBuffer;

/// `DecoderBufferQueue`.
///
/// `front()` gives a shared reference: the queue shares its buffers with the
/// callers that pushed them, so it cannot hand out `&mut` access as the C++
/// does.
pub struct DecoderBufferQueue {
    queue: VecDeque<Rc<DecoderBuffer>>,
    /// A subset of `queue` that holds buffers in strictly increasing timestamp
    /// order. It gives `duration()` while out-of-order buffers are ignored.
    in_order_queue: VecDeque<Rc<DecoderBuffer>>,
    earliest_valid_timestamp: TimeDelta,
    /// Total memory usage in bytes for buffers in the queue.
    memory_usage_in_bytes: usize,
}

impl Default for DecoderBufferQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl DecoderBufferQueue {
    /// `DecoderBufferQueue::DecoderBufferQueue`.
    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            in_order_queue: VecDeque::new(),
            earliest_valid_timestamp: NO_TIMESTAMP,
            memory_usage_in_bytes: 0,
        }
    }

    /// `DecoderBufferQueue::Push`: appends `buffer`. A buffer that comes out
    /// of order is not counted in `duration()`.
    ///
    /// It is invalid to push an end-of-stream buffer.
    pub fn push(&mut self, buffer: Rc<DecoderBuffer>) {
        debug_assert!(!buffer.end_of_stream());

        self.queue.push_back(Rc::clone(&buffer));
        self.memory_usage_in_bytes += buffer.get_memory_usage();

        // FFmpeg returns some packets with no timestamp after seeking. Such a
        // buffer is queued, but takes no part in the duration.
        if buffer.timestamp() == NO_TIMESTAMP {
            return;
        }

        if self.earliest_valid_timestamp == NO_TIMESTAMP {
            self.earliest_valid_timestamp = buffer.timestamp();
        }

        if buffer.timestamp() < self.earliest_valid_timestamp {
            return;
        }

        self.earliest_valid_timestamp = buffer.timestamp();
        self.in_order_queue.push_back(buffer);
    }

    /// `DecoderBufferQueue::Front`: the buffer at the front of the queue.
    ///
    /// # Panics
    ///
    /// Panics when the queue is empty, as the C++ `DCHECK` does.
    pub fn front(&self) -> &DecoderBuffer {
        self.queue
            .front()
            .expect("front() called on an empty DecoderBufferQueue")
    }

    /// `DecoderBufferQueue::Pop`: removes the buffer at the front of the queue.
    ///
    /// # Panics
    ///
    /// Panics when the queue is empty, as the C++ `DCHECK` does.
    pub fn pop(&mut self) -> Rc<DecoderBuffer> {
        let buffer = self
            .queue
            .pop_front()
            .expect("pop() called on an empty DecoderBufferQueue");

        let buffer_data_size = buffer.get_memory_usage();
        debug_assert!(buffer_data_size <= self.memory_usage_in_bytes);
        self.memory_usage_in_bytes = self.memory_usage_in_bytes.saturating_sub(buffer_data_size);

        if self
            .in_order_queue
            .front()
            .is_some_and(|front| Rc::ptr_eq(front, &buffer))
        {
            self.in_order_queue.pop_front();
        }

        buffer
    }

    /// `DecoderBufferQueue::Clear`: removes all queued buffers.
    pub fn clear(&mut self) {
        self.queue.clear();
        self.memory_usage_in_bytes = 0;
        self.in_order_queue.clear();
        self.earliest_valid_timestamp = NO_TIMESTAMP;
    }

    /// `DecoderBufferQueue::IsEmpty`.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// `DecoderBufferQueue::Duration`: the duration of the encoded data in
    /// this queue, measured by the timestamps of the earliest and latest
    /// in-order buffers. Zero when there are fewer than two of them.
    pub fn duration(&self) -> TimeDelta {
        if self.in_order_queue.len() < 2 {
            return TimeDelta::ZERO;
        }
        let start = self.in_order_queue.front().map(|b| b.timestamp());
        let end = self.in_order_queue.back().map(|b| b.timestamp());
        match (start, end) {
            (Some(start), Some(end)) => end - start,
            _ => TimeDelta::ZERO,
        }
    }

    /// `DecoderBufferQueue::memory_usage_in_bytes`: the memory of this queue's
    /// buffers, including their bookkeeping data. The bookkeeping of the queue
    /// itself is not counted.
    pub fn memory_usage_in_bytes(&self) -> usize {
        self.memory_usage_in_bytes
    }

    /// `DecoderBufferQueue::queue_size`: the number of buffers in the queue.
    pub fn queue_size(&self) -> usize {
        self.queue.len()
    }
}

#[cfg(test)]
#[path = "decoder_buffer_queue_tests.rs"]
mod tests;
