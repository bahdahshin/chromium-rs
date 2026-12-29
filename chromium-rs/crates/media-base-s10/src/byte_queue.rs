// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/byte_queue.h` and `.cc`: a queue of bytes that grows as
//! needed and reuses its memory.

/// `ByteQueue`: appends bytes at the back, removes them from the front, and
/// reads the bytes in between as one slice.
#[derive(Debug)]
pub struct ByteQueue {
    /// Offset from the start of `buffer` that marks the front of the queue.
    offset: usize,
    /// The backing memory. Its length is the capacity.
    buffer: Vec<u8>,
    /// The number of queued bytes, starting at `offset`.
    len: usize,
}

const DEFAULT_QUEUE_SIZE: usize = 1024;

/// `MallocHeapArray`: a zeroed buffer of `size` bytes, or `None` when the
/// memory cannot be allocated. The C++ leaves the memory uninitialised; here
/// it is zeroed, because Rust has no uninitialised bytes to hand out.
fn malloc_buffer(size: usize) -> Option<Vec<u8>> {
    let mut buffer = Vec::new();
    buffer.try_reserve_exact(size).ok()?;
    buffer.resize(size, 0);
    Some(buffer)
}

impl Default for ByteQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl ByteQueue {
    /// `ByteQueue::ByteQueue`.
    ///
    /// # Panics
    ///
    /// Panics when the initial 1024-byte buffer cannot be allocated, as the C++
    /// `CHECK` does.
    pub fn new() -> Self {
        let buffer = malloc_buffer(DEFAULT_QUEUE_SIZE);
        assert!(buffer.is_some(), "could not allocate the initial ByteQueue");
        Self {
            offset: 0,
            buffer: buffer.unwrap_or_default(),
            len: 0,
        }
    }

    /// `ByteQueue::Reset`: makes the queue empty. The memory is kept.
    pub fn reset(&mut self) {
        self.offset = 0;
        self.len = 0;
    }

    /// `ByteQueue::Push`: appends `data` at the back. If the allocation fails,
    /// `data` is not appended and this returns false.
    #[must_use]
    pub fn push(&mut self, data: &[u8]) -> bool {
        debug_assert!(!data.is_empty());

        // This can never overflow, since the sizes are bounded by the memory
        // that holds them.
        let size_needed = self.len + data.len();

        if size_needed > self.buffer.len() {
            // Growth is based on base::circular_deque, which grows at 25%.
            let safe_size = self.buffer.len() + self.buffer.len() / 4;
            let new_size = size_needed.max(safe_size);

            // The new backing buffer is not allocated in place: realloc would
            // need an extra move to pack the data at offset 0, so copy the
            // queued bytes ourselves instead. Allocation failure is reported
            // to the caller, since callers may have a fallback for it.
            let Some(mut new_buffer) = malloc_buffer(new_size) else {
                return false;
            };
            new_buffer[..self.len].copy_from_slice(self.data());
            self.buffer = new_buffer;
            self.offset = 0;
        } else if self.offset + size_needed > self.buffer.len() {
            // The buffer is big enough, but the data has to move to the front.
            self.buffer
                .copy_within(self.offset..self.offset + self.len, 0);
            self.offset = 0;
        }

        let start = self.offset + self.len;
        self.buffer[start..start + data.len()].copy_from_slice(data);
        self.len = size_needed;
        true
    }

    /// `ByteQueue::Pop`: removes `count` bytes from the front of the queue.
    ///
    /// # Panics
    ///
    /// Panics when `count` is negative or more than `Data()` holds, as the C++
    /// `CHECK`s do.
    pub fn pop(&mut self, count: i32) {
        let count = usize::try_from(count).ok();
        let Some(count) = count.filter(|&count| count <= self.len) else {
            panic!("ByteQueue::pop: count is out of range");
        };
        self.offset += count;
        self.len -= count;

        // Move the offset back to 0 if we have reached the end of the buffer.
        if self.offset == self.buffer.len() {
            debug_assert!(self.len == 0);
            self.offset = 0;
        }
    }

    /// `ByteQueue::Data`: a read-only view of the queued bytes. It is valid
    /// only until the next `push()` or `pop()`.
    pub fn data(&self) -> &[u8] {
        self.buffer
            .get(self.offset..self.offset + self.len)
            .unwrap_or(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_empty() {
        let queue = ByteQueue::new();
        assert!(queue.data().is_empty());
    }

    #[test]
    fn push_and_pop_keep_order() {
        let mut queue = ByteQueue::new();
        assert!(queue.push(&[1, 2, 3]));
        assert!(queue.push(&[4, 5]));
        assert_eq!(queue.data(), &[1, 2, 3, 4, 5]);
        queue.pop(2);
        assert_eq!(queue.data(), &[3, 4, 5]);
        queue.pop(3);
        assert!(queue.data().is_empty());
    }

    #[test]
    fn reset_empties_the_queue() {
        let mut queue = ByteQueue::new();
        assert!(queue.push(&[9, 9]));
        queue.reset();
        assert!(queue.data().is_empty());
        assert!(queue.push(&[7]));
        assert_eq!(queue.data(), &[7]);
    }

    #[test]
    fn grows_past_the_default_size() {
        let mut queue = ByteQueue::new();
        let first: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        let second: Vec<u8> = (0..3000u32).map(|i| (i % 199) as u8).collect();
        assert!(queue.push(&first));
        assert!(queue.push(&second));
        let mut expected = first.clone();
        expected.extend_from_slice(&second);
        assert_eq!(queue.data(), expected.as_slice());
    }

    #[test]
    fn moves_data_to_the_front_when_the_end_is_reached() {
        let mut queue = ByteQueue::new();
        let filler = vec![0u8; 1000];
        assert!(queue.push(&filler));
        queue.pop(900);
        // The free room at the back is smaller than the new data, but the
        // buffer is big enough: the queued bytes move to the front.
        let data = vec![5u8; 100];
        assert!(queue.push(&data));
        assert_eq!(queue.data().len(), 200);
        assert!(queue.data()[..100].iter().all(|&b| b == 0));
        assert!(queue.data()[100..].iter().all(|&b| b == 5));
    }

    #[test]
    fn pop_of_everything_resets_the_offset() {
        let mut queue = ByteQueue::new();
        assert!(queue.push(&[1; 1024]));
        queue.pop(1024);
        assert!(queue.data().is_empty());
        assert!(queue.push(&[2, 3]));
        assert_eq!(queue.data(), &[2, 3]);
    }

    #[test]
    #[should_panic]
    fn pop_more_than_queued_panics() {
        let mut queue = ByteQueue::new();
        assert!(queue.push(&[1]));
        queue.pop(2);
    }

    #[test]
    #[should_panic]
    fn pop_negative_panics() {
        let mut queue = ByteQueue::new();
        assert!(queue.push(&[1]));
        queue.pop(-1);
    }
}
