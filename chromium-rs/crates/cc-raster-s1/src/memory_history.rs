// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/resources/memory_history.h` and `.cc`.
//!
//! The ring buffer of `base/containers/ring_buffer.h` is here too, with the
//! part that the history uses: it is not in `chromium-base`.

/// `base::RingBuffer<T, kSize>`: keeps the last `N` values.
pub struct RingBuffer<T, const N: usize> {
    buffer: [T; N],
    current_index: usize,
}

impl<T: Default, const N: usize> Default for RingBuffer<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Default, const N: usize> RingBuffer<T, N> {
    /// `RingBuffer()`: no value is filled yet.
    pub fn new() -> Self {
        Self {
            buffer: std::array::from_fn(|_| T::default()),
            current_index: 0,
        }
    }
}

impl<T, const N: usize> RingBuffer<T, N> {
    /// `BufferSize()`.
    pub fn buffer_size(&self) -> usize {
        N
    }

    /// `CurrentIndex()`.
    pub fn current_index(&self) -> usize {
        self.current_index
    }

    /// `IsFilledIndex(n)`: true if a value was saved to index `n`.
    pub fn is_filled_index(&self, n: usize) -> bool {
        self.is_filled_buffer_index(self.buffer_index(n))
    }

    /// `ReadBuffer(n)`: the value at index `n`. 0 is the oldest value, and
    /// `buffer_size() - 1` the newest.
    ///
    /// # Panics
    ///
    /// Panics if no value was saved to index `n`.
    pub fn read_buffer(&self, n: usize) -> &T {
        let buffer_index = self.buffer_index(n);
        assert!(
            self.is_filled_buffer_index(buffer_index),
            "CHECK failed: ring buffer index is not filled"
        );
        &self.buffer[buffer_index]
    }

    /// `SaveToBuffer(value)`: stores the value as the newest.
    pub fn save_to_buffer(&mut self, value: T) {
        let index = self.buffer_index(0);
        self.buffer[index] = value;
        self.current_index = self.current_index.wrapping_add(1);
    }

    /// `Clear()`.
    pub fn clear(&mut self) {
        self.current_index = 0;
    }

    /// `Begin()`: an iterator at the oldest value.
    pub fn begin(&self) -> RingBufferIterator<'_, T, N> {
        if self.current_index < N {
            RingBufferIterator::new(self, N - self.current_index)
        } else {
            RingBufferIterator::new(self, 0)
        }
    }

    /// `End()`: an iterator at the newest value.
    pub fn end(&self) -> RingBufferIterator<'_, T, N> {
        RingBufferIterator::new(self, N - 1)
    }

    fn buffer_index(&self, n: usize) -> usize {
        self.current_index.wrapping_add(n) % N
    }

    fn is_filled_buffer_index(&self, buffer_index: usize) -> bool {
        buffer_index < self.current_index
    }
}

/// `RingBuffer::Iterator`: it reads the buffer, and goes from the oldest
/// value to the newest.
pub struct RingBufferIterator<'a, T, const N: usize> {
    buffer: &'a RingBuffer<T, N>,
    index: usize,
    out_of_range: bool,
}

impl<'a, T, const N: usize> RingBufferIterator<'a, T, N> {
    fn new(buffer: &'a RingBuffer<T, N>, index: usize) -> Self {
        Self {
            buffer,
            index,
            out_of_range: false,
        }
    }

    /// `index()`.
    pub fn index(&self) -> usize {
        self.index
    }

    /// `operator bool`: true if the iterator points at a saved value.
    pub fn is_valid(&self) -> bool {
        !self.out_of_range && self.buffer.is_filled_index(self.index)
    }

    /// `operator->` and `operator*`: the value at the iterator.
    ///
    /// # Panics
    ///
    /// Panics if the iterator points at no saved value.
    pub fn value(&self) -> &'a T {
        self.buffer.read_buffer(self.index)
    }

    /// `operator++`.
    pub fn advance(&mut self) {
        self.index += 1;
        if self.index == N {
            self.out_of_range = true;
        }
    }

    /// `operator--`.
    pub fn retreat(&mut self) {
        if self.index == 0 {
            self.out_of_range = true;
        }
        self.index = self.index.wrapping_sub(1);
    }
}

/// One sample of the memory history.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub total_budget_in_bytes: usize,
    pub total_bytes_used: i64,
    pub had_enough_memory: bool,
}

/// `MemoryHistory::RingBufferType`.
pub type RingBufferType = RingBuffer<Entry, 80>;

/// `cc::MemoryHistory`: the last 80 memory samples.
pub struct MemoryHistory {
    ring_buffer: RingBufferType,
}

impl MemoryHistory {
    /// `MemoryHistory::Create()`.
    pub fn create() -> Box<MemoryHistory> {
        Box::new(Self::new())
    }

    fn new() -> Self {
        Self {
            ring_buffer: RingBuffer::new(),
        }
    }

    /// `HistorySize()`.
    pub fn history_size(&self) -> usize {
        self.ring_buffer.buffer_size()
    }

    /// `SaveEntry(entry)`.
    pub fn save_entry(&mut self, entry: &Entry) {
        self.ring_buffer.save_to_buffer(*entry);
    }

    /// `Begin()`.
    pub fn begin(&self) -> RingBufferIterator<'_, Entry, 80> {
        self.ring_buffer.begin()
    }

    /// `End()`.
    pub fn end(&self) -> RingBufferIterator<'_, Entry, 80> {
        self.ring_buffer.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_entries_in_order() {
        let mut history = MemoryHistory::create();
        assert_eq!(history.history_size(), 80);
        assert!(!history.begin().is_valid());
        for i in 0..100 {
            history.save_entry(&Entry {
                total_budget_in_bytes: i,
                total_bytes_used: i as i64,
                had_enough_memory: i % 2 == 0,
            });
        }
        // The oldest of the last 80 entries comes first.
        let mut it = history.begin();
        let mut seen = Vec::new();
        while it.is_valid() {
            seen.push(it.value().total_budget_in_bytes);
            it.advance();
        }
        assert_eq!(seen.len(), 80);
        assert_eq!(seen.first(), Some(&20));
        assert_eq!(seen.last(), Some(&99));
        assert_eq!(history.end().value().total_budget_in_bytes, 99);
    }

    #[test]
    fn partly_filled_buffer_starts_at_the_first_value() {
        let mut history = MemoryHistory::create();
        history.save_entry(&Entry {
            total_budget_in_bytes: 7,
            total_bytes_used: 3,
            had_enough_memory: true,
        });
        let it = history.begin();
        assert!(it.is_valid());
        assert_eq!(it.index(), 79);
        assert_eq!(it.value().total_bytes_used, 3);
        assert!(it.value().had_enough_memory);
        let mut it = history.end();
        assert!(it.is_valid());
        it.advance();
        assert!(!it.is_valid());
        // Going back does not clear the end that was passed, as in C++.
        it.retreat();
        assert!(!it.is_valid());
        assert_eq!(it.index(), 79);
    }

    #[test]
    fn ring_buffer_clear_and_reads() {
        let mut ring: RingBuffer<u8, 3> = RingBuffer::new();
        assert_eq!(ring.buffer_size(), 3);
        assert!(!ring.is_filled_index(0));
        ring.save_to_buffer(1);
        ring.save_to_buffer(2);
        // The oldest value is at 1, the newest at 2.
        assert_eq!(*ring.read_buffer(1), 1);
        assert_eq!(*ring.read_buffer(2), 2);
        ring.clear();
        assert_eq!(ring.current_index(), 0);
        assert!(!ring.is_filled_index(0));
    }
}
