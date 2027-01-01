// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/seekable_buffer.{h,cc}`.
//!
//! A queue of data buffers with a read position. Data can be read, peeked and
//! seeked in both directions. Buffers behind the read position are kept up to
//! a backward capacity, and buffers ahead of it are counted against a forward
//! capacity.
//!
//! The C++ keeps the totals in `base::CheckedNumeric` and crashes when they
//! overflow. The Rust totals saturate instead: a total of `usize::MAX` bytes
//! cannot be held in memory.

use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s12::data_buffer::DataBuffer;

/// Returns `min(a, b)` as a `usize`.
fn min_usize(a: usize, b: usize) -> usize {
    a.min(b)
}

/// A seekable queue of data buffers. See the module documentation.
#[derive(Debug)]
pub struct SeekableBuffer {
    buffers: VecDeque<Rc<DataBuffer>>,
    // Index of the buffer that holds the read position. `buffers.len()` is the
    // end marker, as `buffers_.end()` is in the C++ code.
    current_buffer: usize,
    current_buffer_offset: usize,
    backward_capacity: usize,
    backward_bytes: usize,
    forward_capacity: usize,
    forward_bytes: usize,
    // The last timestamp seen, in case `buffers` is empty when the owner asks.
    current_time: TimeDelta,
}

impl SeekableBuffer {
    /// Creates a buffer with `backward_capacity` and `forward_capacity`, both in
    /// bytes.
    pub fn new(backward_capacity: usize, forward_capacity: usize) -> Self {
        Self {
            buffers: VecDeque::new(),
            current_buffer: 0,
            current_buffer_offset: 0,
            backward_capacity,
            backward_bytes: 0,
            forward_capacity,
            forward_bytes: 0,
            current_time: NO_TIMESTAMP,
        }
    }

    /// Clears the buffer queue.
    pub fn clear(&mut self) {
        self.buffers.clear();
        self.current_buffer = 0;
        self.current_buffer_offset = 0;
        self.backward_bytes = 0;
        self.forward_bytes = 0;
        self.current_time = NO_TIMESTAMP;
    }

    /// Reads from the current read position into `data`, up to its size.
    /// Returns the number of bytes read, and advances the read position by that
    /// amount. Evicts backward buffers if the backward capacity is exceeded.
    pub fn read(&mut self, data: &mut [u8]) -> usize {
        let size = data.len();
        self.internal_read(Some(data), size, true, 0)
    }

    /// Copies bytes from the current position into `data`, up to its size,
    /// without advancing. May start `forward_offset` bytes past the current
    /// position. Returns the number of bytes copied.
    pub fn peek(&mut self, data: &mut [u8], forward_offset: usize) -> usize {
        let size = data.len();
        self.internal_read(Some(data), size, false, forward_offset)
    }

    /// Returns the part of the current buffer that is ready for consumption, or
    /// an empty slice if no data is left in the queue. The slice becomes invalid
    /// when `read`, `append` or `seek` is called.
    pub fn get_current_chunk(&self) -> &[u8] {
        let mut current_buffer = self.current_buffer;
        let mut current_buffer_offset = self.current_buffer_offset;
        loop {
            let Some(buffer) = self.buffers.get(current_buffer) else {
                return &[];
            };
            if current_buffer_offset < buffer.size() {
                return buffer.data().get(current_buffer_offset..).unwrap_or(&[]);
            }
            current_buffer += 1;
            current_buffer_offset = 0;
        }
    }

    /// Appends `buffer_in` to this buffer. Returns false if the caller should
    /// stop appending, because the forward capacity is reached. The data is
    /// added in any case.
    pub fn append_buffer(&mut self, buffer_in: &Rc<DataBuffer>) -> bool {
        if self.buffers.is_empty() && buffer_in.timestamp() != NO_TIMESTAMP {
            self.current_time = buffer_in.timestamp();
        }
        let was_end = self.current_buffer == self.buffers.len();
        self.buffers.push_back(Rc::clone(buffer_in));
        if was_end {
            self.current_buffer = 0;
        }
        self.forward_bytes = self.forward_bytes.saturating_add(buffer_in.size());
        self.forward_bytes() < self.forward_capacity
    }

    /// Appends a copy of `data`. Same result as `append_buffer`. Empty data is
    /// not stored.
    pub fn append(&mut self, data: &[u8]) -> bool {
        if !data.is_empty() {
            let buffer = Rc::new(DataBuffer::copy_from(data));
            return self.append_buffer(&buffer);
        }
        self.forward_bytes() < self.forward_capacity
    }

    /// Moves the read position by `offset` bytes: forward if positive, backward
    /// if negative. Returns false, and does not move, if there are not enough
    /// bytes buffered in that direction.
    pub fn seek(&mut self, offset: isize) -> bool {
        if offset > 0 {
            return self.seek_forward(offset.unsigned_abs());
        }
        if offset < 0 {
            return self.seek_backward(offset.unsigned_abs());
        }
        true
    }

    /// Returns the number of bytes buffered beyond the read position.
    pub fn forward_bytes(&self) -> usize {
        self.forward_bytes
    }

    /// Returns the number of bytes buffered before the read position.
    pub fn backward_bytes(&self) -> usize {
        self.backward_bytes
    }

    /// Sets the forward capacity, in bytes.
    pub fn set_forward_capacity(&mut self, new_forward_capacity: usize) {
        self.forward_capacity = new_forward_capacity;
    }

    /// Returns the maximum number of bytes kept in the forward direction.
    pub fn forward_capacity(&self) -> usize {
        self.forward_capacity
    }

    /// Returns the timestamp of the read position: the timestamp of the current
    /// buffer plus the part of its duration that corresponds to the offset. If
    /// no buffer read from had a timestamp, returns `NO_TIMESTAMP`.
    pub fn current_time(&self) -> TimeDelta {
        self.current_time
    }

    /// Reads up to `size` bytes into `dest` when it is given, or only advances
    /// the position when it is `None`. Returns the number of bytes taken.
    fn internal_read(
        &mut self,
        mut dest: Option<&mut [u8]>,
        size: usize,
        advance_position: bool,
        forward_offset: usize,
    ) -> usize {
        let mut current_buffer = self.current_buffer;
        let mut current_buffer_offset = self.current_buffer_offset;
        let mut bytes_to_skip = forward_offset;
        let mut bytes_taken = 0usize;
        while bytes_taken < size {
            let Some(buffer) = self.buffers.get(current_buffer).cloned() else {
                break;
            };
            let buffer_data = buffer.data().get(current_buffer_offset..).unwrap_or(&[]);
            if bytes_to_skip == 0 {
                let copied = min_usize(size - bytes_taken, buffer_data.len());
                if let Some(dest) = dest.as_deref_mut() {
                    let target = dest.get_mut(bytes_taken..bytes_taken + copied);
                    let source = buffer_data.get(..copied);
                    if let (Some(target), Some(source)) = (target, source) {
                        target.copy_from_slice(source);
                    }
                }
                bytes_taken += copied;
                current_buffer_offset += copied;
            } else {
                let skipped = min_usize(buffer_data.len(), bytes_to_skip);
                current_buffer_offset += skipped;
                bytes_to_skip -= skipped;
            }
            if current_buffer_offset == buffer.size() {
                if advance_position {
                    self.update_current_time(current_buffer, current_buffer_offset);
                }
                if current_buffer + 1 >= self.buffers.len() {
                    break;
                }
                current_buffer += 1;
                current_buffer_offset = 0;
            }
        }
        if advance_position {
            self.forward_bytes = self.forward_bytes.saturating_sub(bytes_taken);
            self.backward_bytes = self.backward_bytes.saturating_add(bytes_taken);
            assert!(
                self.current_buffer < self.buffers.len() || self.forward_bytes == 0,
                "CHECK(current_buffer_ != buffers_.end() || forward_bytes() == 0)"
            );
            self.current_buffer = current_buffer;
            self.current_buffer_offset = current_buffer_offset;
            self.update_current_time(self.current_buffer, self.current_buffer_offset);
            self.evict_backward_buffers();
        }
        bytes_taken
    }

    /// Moves the read position forward by `num_bytes`. Returns false, and does
    /// not move, if fewer bytes are buffered ahead.
    fn seek_forward(&mut self, num_bytes: usize) -> bool {
        if num_bytes > self.forward_bytes() {
            return false;
        }
        let bytes_taken = self.internal_read(None, num_bytes, true, 0);
        assert_eq!(bytes_taken, num_bytes, "CHECK_EQ(bytes_taken, num_bytes)");
        true
    }

    /// Moves the read position backward by `num_bytes`. Returns false, and does
    /// not move, if fewer bytes are buffered behind.
    fn seek_backward(&mut self, num_bytes: usize) -> bool {
        if num_bytes > self.backward_bytes() {
            return false;
        }
        let mut bytes_taken = 0usize;
        while bytes_taken < num_bytes {
            assert!(
                self.current_buffer < self.buffers.len(),
                "CHECK(current_buffer_ != end)"
            );
            let consumed = min_usize(num_bytes - bytes_taken, self.current_buffer_offset);
            self.current_buffer_offset -= consumed;
            bytes_taken += consumed;
            self.forward_bytes = self.forward_bytes.saturating_add(consumed);
            self.backward_bytes = self.backward_bytes.saturating_sub(consumed);
            if self.current_buffer_offset == 0 {
                if self.current_buffer == 0 {
                    break;
                }
                self.current_buffer -= 1;
                self.current_buffer_offset = self
                    .buffers
                    .get(self.current_buffer)
                    .map_or(0, |b| b.size());
            }
        }
        self.update_current_time(self.current_buffer, self.current_buffer_offset);
        assert_eq!(bytes_taken, num_bytes, "CHECK_EQ(bytes_taken, num_bytes)");
        true
    }

    /// Drops the buffers before the read position while the backward bytes
    /// exceed the backward capacity.
    fn evict_backward_buffers(&mut self) {
        while self.backward_bytes() > self.backward_capacity {
            if self.current_buffer == 0 {
                break;
            }
            let Some(first) = self.buffers.pop_front() else {
                break;
            };
            self.backward_bytes = self.backward_bytes.saturating_sub(first.size());
            // The read position moves with the buffers it points at.
            self.current_buffer -= 1;
        }
    }

    /// Sets `current_time` to the time at `offset` within the buffer at
    /// `buffer`, if that buffer has a timestamp.
    fn update_current_time(&mut self, buffer: usize, offset: usize) {
        let Some(found) = self.buffers.get(buffer) else {
            return;
        };
        if found.timestamp() == NO_TIMESTAMP {
            return;
        }
        assert!(offset <= found.size(), "CHECK_LE(offset, buffer->size())");
        let Some(time_offset) =
            compute_time_offset(found.duration().in_micros(), offset, found.size())
        else {
            return;
        };
        self.current_time = found.timestamp() + TimeDelta::from_micros(time_offset);
    }
}

/// Returns `duration_micros * offset / size` as the C++ computes it. The C++
/// multiplies an `int64_t` by a `size_t`, so the product is unsigned and wraps
/// around. Returns `None` when `size` is zero.
fn compute_time_offset(duration_micros: i64, offset: usize, size: usize) -> Option<i64> {
    let product = (duration_micros as u64).wrapping_mul(offset as u64);
    let quotient = product.checked_div(size as u64)?;
    Some(quotient as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA_SIZE: usize = 409600;
    const BUFFER_SIZE: usize = 4096;
    const WRITE_SIZE: usize = 512;

    /// Generator for the test data and the random sizes. The C++ test uses
    /// `rand()` and `base::RandGenerator`; this deterministic generator gives
    /// other values, and the checks compare against the generated data.
    struct TestRng {
        state: u64,
    }

    impl TestRng {
        fn new(seed: u64) -> Self {
            Self { state: seed }
        }

        fn next_u32(&mut self) -> u32 {
            self.state = self
                .state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.state >> 33) as u32
        }

        /// Returns a number in `[0, maximum]`.
        fn get_random_number(&mut self, maximum: usize) -> usize {
            let range = maximum as u64 + 1;
            (u64::from(self.next_u32()) % range) as usize
        }
    }

    struct Fixture {
        rng: TestRng,
        buffer: SeekableBuffer,
        data: Vec<u8>,
        write_buffer: Vec<u8>,
    }

    impl Fixture {
        fn new() -> Self {
            let mut rng = TestRng::new(0x9876_5432);
            let data = (0..DATA_SIZE)
                .map(|_| (rng.next_u32() & 0xff) as u8)
                .collect();
            Self {
                rng,
                buffer: SeekableBuffer::new(BUFFER_SIZE, BUFFER_SIZE),
                data,
                write_buffer: vec![0; DATA_SIZE],
            }
        }

        fn random(&mut self, maximum: usize) -> usize {
            self.rng.get_random_number(maximum)
        }

        fn data_at(&self, start: usize, len: usize) -> &[u8] {
            &self.data[start..start + len]
        }
    }

    #[test]
    fn random_read_write() {
        let mut f = Fixture::new();
        let mut write_position = 0usize;
        let mut read_position = 0usize;
        while read_position < DATA_SIZE {
            let write_size = f.random(BUFFER_SIZE).min(DATA_SIZE - write_position);
            let chunk = f.data[write_position..write_position + write_size].to_vec();
            let should_append = f.buffer.append(&chunk);
            write_position += write_size;
            assert!(write_position >= read_position);
            assert_eq!(write_position - read_position, f.buffer.forward_bytes());
            assert_eq!(
                should_append,
                f.buffer.forward_bytes() < BUFFER_SIZE,
                "Incorrect buffer full reported"
            );

            let peek_size = f.random(BUFFER_SIZE);
            let bytes_copied = f.buffer.peek(&mut f.write_buffer[..peek_size], 0);
            assert!(peek_size >= bytes_copied);
            assert_eq!(
                &f.write_buffer[..bytes_copied],
                f.data_at(read_position, bytes_copied)
            );

            let read_size = f.random(BUFFER_SIZE);
            let bytes_read = f.buffer.read(&mut f.write_buffer[..read_size]);
            assert!(read_size >= bytes_read);
            assert_eq!(
                &f.write_buffer[..bytes_read],
                f.data_at(read_position, bytes_read)
            );
            read_position += bytes_read;
            assert!(write_position >= read_position);
            assert_eq!(write_position - read_position, f.buffer.forward_bytes());
        }
    }

    #[test]
    fn read_write_seek() {
        let mut f = Fixture::new();
        let read_size = WRITE_SIZE / 4;
        for _ in 0..10 {
            for j in (0..BUFFER_SIZE).step_by(WRITE_SIZE) {
                let chunk = f.data[j..j + WRITE_SIZE].to_vec();
                let should_append = f.buffer.append(&chunk);
                assert_eq!(
                    j < BUFFER_SIZE - WRITE_SIZE,
                    should_append,
                    "Incorrect buffer full reported"
                );
                assert_eq!(j + WRITE_SIZE, f.buffer.forward_bytes());
            }
            let mut read_position = 0usize;
            let mut forward_bytes = BUFFER_SIZE;
            for _ in (0..BUFFER_SIZE).step_by(WRITE_SIZE) {
                assert_eq!(read_size, f.buffer.read(&mut f.write_buffer[..read_size]));
                forward_bytes -= read_size;
                assert_eq!(forward_bytes, f.buffer.forward_bytes());
                assert_eq!(
                    &f.write_buffer[..read_size],
                    f.data_at(read_position, read_size)
                );
                read_position += read_size;

                assert!(f.buffer.seek(2 * read_size as isize));
                forward_bytes -= 2 * read_size;
                read_position += 2 * read_size;
                assert_eq!(forward_bytes, f.buffer.forward_bytes());

                assert_eq!(
                    read_size,
                    f.buffer.peek(&mut f.write_buffer[..read_size], 0)
                );
                assert_eq!(forward_bytes, f.buffer.forward_bytes());
                assert_eq!(
                    &f.write_buffer[..read_size],
                    f.data_at(read_position, read_size)
                );

                assert_eq!(read_size, f.buffer.read(&mut f.write_buffer[..read_size]));
                forward_bytes -= read_size;
                assert_eq!(forward_bytes, f.buffer.forward_bytes());
                assert_eq!(
                    &f.write_buffer[..read_size],
                    f.data_at(read_position, read_size)
                );
                read_position += read_size;

                assert!(f.buffer.seek(-3 * read_size as isize));
                forward_bytes += 3 * read_size;
                read_position -= 3 * read_size;
                assert_eq!(forward_bytes, f.buffer.forward_bytes());
                assert_eq!(
                    read_size,
                    f.buffer.peek(&mut f.write_buffer[..read_size], 0)
                );
                assert_eq!(forward_bytes, f.buffer.forward_bytes());
                assert_eq!(
                    &f.write_buffer[..read_size],
                    f.data_at(read_position, read_size)
                );

                assert_eq!(read_size, f.buffer.read(&mut f.write_buffer[..read_size]));
                forward_bytes -= read_size;
                assert_eq!(forward_bytes, f.buffer.forward_bytes());
                assert_eq!(
                    &f.write_buffer[..read_size],
                    f.data_at(read_position, read_size)
                );
                read_position += read_size;

                assert_eq!(
                    read_size,
                    f.buffer.peek(&mut f.write_buffer[..read_size], 0)
                );
                assert_eq!(forward_bytes, f.buffer.forward_bytes());
                assert_eq!(
                    &f.write_buffer[..read_size],
                    f.data_at(read_position, read_size)
                );

                assert_eq!(read_size, f.buffer.read(&mut f.write_buffer[..read_size]));
                forward_bytes -= read_size;
                assert_eq!(forward_bytes, f.buffer.forward_bytes());
                assert_eq!(
                    &f.write_buffer[..read_size],
                    f.data_at(read_position, read_size)
                );
                read_position += read_size;

                assert!(f.buffer.seek(read_size as isize));
                forward_bytes -= read_size;
                read_position += read_size;
                assert_eq!(forward_bytes, f.buffer.forward_bytes());
            }
        }
    }

    #[test]
    fn buffer_full() {
        let mut f = Fixture::new();
        let max_write_size = 2 * BUFFER_SIZE;
        for i in (0..BUFFER_SIZE - WRITE_SIZE).step_by(WRITE_SIZE) {
            let chunk = f.data[i..i + WRITE_SIZE].to_vec();
            assert!(f.buffer.append(&chunk));
            assert_eq!(i + WRITE_SIZE, f.buffer.forward_bytes());
        }
        for i in (f.buffer.forward_bytes()..max_write_size).step_by(WRITE_SIZE) {
            let chunk = f.data[i..i + WRITE_SIZE].to_vec();
            assert!(!f.buffer.append(&chunk));
            assert_eq!(i + WRITE_SIZE, f.buffer.forward_bytes());
        }
        let mut read_position = 0usize;
        while f.buffer.forward_bytes() != 0 {
            let read_size = f.random(BUFFER_SIZE);
            let forward_bytes = f.buffer.forward_bytes();
            let bytes_read = f.buffer.read(&mut f.write_buffer[..read_size]);
            assert_eq!(bytes_read, read_size.min(forward_bytes));
            assert_eq!(
                &f.write_buffer[..bytes_read],
                f.data_at(read_position, bytes_read)
            );
            read_position += bytes_read;
            assert!(max_write_size >= read_position);
            assert_eq!(max_write_size - read_position, f.buffer.forward_bytes());
        }
        assert_eq!(0, f.buffer.forward_bytes());
        assert_eq!(0, f.buffer.read(&mut f.write_buffer[..1]));
    }

    #[test]
    fn seek_backward() {
        let mut f = Fixture::new();
        assert_eq!(0, f.buffer.forward_bytes());
        assert_eq!(0, f.buffer.backward_bytes());
        assert!(!f.buffer.seek(1));
        assert!(!f.buffer.seek(-1));
        let read_size = 256;
        for i in (0..BUFFER_SIZE).step_by(WRITE_SIZE) {
            let chunk = f.data[i..i + WRITE_SIZE].to_vec();
            f.buffer.append(&chunk);
        }
        for i in (0..BUFFER_SIZE).step_by(read_size) {
            assert_eq!(read_size, f.buffer.read(&mut f.write_buffer[..read_size]));
            assert_eq!(&f.write_buffer[..read_size], f.data_at(i, read_size));
        }
        assert!(f.buffer.seek(-(BUFFER_SIZE as isize)));
        assert!(!f.buffer.seek(-1));
        for i in (0..BUFFER_SIZE).step_by(read_size) {
            assert_eq!(read_size, f.buffer.read(&mut f.write_buffer[..read_size]));
            assert_eq!(&f.write_buffer[..read_size], f.data_at(i, read_size));
        }
    }

    #[test]
    fn get_current_chunk() {
        let mut f = Fixture::new();
        let seek_size = WRITE_SIZE / 3;
        let chunk = f.data[..WRITE_SIZE].to_vec();
        let buffer = Rc::new(DataBuffer::copy_from(&chunk));
        assert!(f.buffer.get_current_chunk().is_empty());
        f.buffer.append_buffer(&buffer);
        let data = f.buffer.get_current_chunk();
        assert_eq!(data, buffer.data());
        assert_eq!(data.len(), buffer.size());
        assert!(f.buffer.seek(seek_size as isize));
        let new_data = f.buffer.get_current_chunk();
        assert!(!new_data.is_empty());
        assert_eq!(new_data, &buffer.data()[seek_size..]);
        assert_eq!(new_data.len(), buffer.size() - seek_size);
    }

    #[test]
    fn seek_forward() {
        let mut f = Fixture::new();
        let mut write_position = 0usize;
        let mut read_position = 0usize;
        while read_position < DATA_SIZE {
            for _ in 0..10 {
                if write_position >= DATA_SIZE {
                    break;
                }
                let write_size = f.random(BUFFER_SIZE).min(DATA_SIZE - write_position);
                let chunk = f.data[write_position..write_position + write_size].to_vec();
                let should_append = f.buffer.append(&chunk);
                write_position += write_size;
                assert!(write_position >= read_position);
                assert_eq!(write_position - read_position, f.buffer.forward_bytes());
                assert_eq!(
                    should_append,
                    f.buffer.forward_bytes() < BUFFER_SIZE,
                    "Incorrect buffer full status reported"
                );
            }
            let seek_size = f.random(BUFFER_SIZE);
            if f.buffer.seek(seek_size as isize) {
                read_position += seek_size;
            }
            assert!(write_position >= read_position);
            assert_eq!(write_position - read_position, f.buffer.forward_bytes());
            let read_size = f.random(BUFFER_SIZE);
            let bytes_read = f.buffer.read(&mut f.write_buffer[..read_size]);
            assert!(read_size >= bytes_read);
            assert_eq!(
                &f.write_buffer[..bytes_read],
                f.data_at(read_position, bytes_read)
            );
            read_position += bytes_read;
            assert!(write_position >= read_position);
            assert_eq!(write_position - read_position, f.buffer.forward_bytes());
        }
    }

    #[test]
    fn all_methods() {
        let mut f = Fixture::new();
        assert_eq!(0, f.buffer.read(&mut f.write_buffer[..0]));
        assert_eq!(0, f.buffer.read(&mut f.write_buffer[..1]));
        assert!(f.buffer.seek(0));
        assert!(!f.buffer.seek(-1));
        assert!(!f.buffer.seek(1));
        assert_eq!(0, f.buffer.forward_bytes());
        assert_eq!(0, f.buffer.backward_bytes());
    }

    #[test]
    fn get_time() {
        // (first timestamp in micros or NO_TIMESTAMP, duration seconds,
        // consumed bytes, expected time in micros or NO_TIMESTAMP)
        let none = NO_TIMESTAMP.in_micros();
        let half = WRITE_SIZE / 2;
        let tests: [(i64, i64, usize, i64); 27] = [
            (none, 1_000_000, 0, none),
            (none, 4_000_000, 0, none),
            (none, 8_000_000, 0, none),
            (none, 1_000_000, half, none),
            (none, 4_000_000, half, none),
            (none, 8_000_000, half, none),
            (none, 1_000_000, WRITE_SIZE, none),
            (none, 4_000_000, WRITE_SIZE, none),
            (none, 8_000_000, WRITE_SIZE, none),
            (0, 1_000_000, 0, 0),
            (0, 4_000_000, 0, 0),
            (0, 8_000_000, 0, 0),
            (0, 1_000_000, half, 500_000),
            (0, 4_000_000, half, 2_000_000),
            (0, 8_000_000, half, 4_000_000),
            (0, 1_000_000, WRITE_SIZE, 1_000_000),
            (0, 4_000_000, WRITE_SIZE, 4_000_000),
            (0, 8_000_000, WRITE_SIZE, 8_000_000),
            (5, 1_000_000, 0, 5),
            (5, 4_000_000, 0, 5),
            (5, 8_000_000, 0, 5),
            (5, 1_000_000, half, 500_005),
            (5, 4_000_000, half, 2_000_005),
            (5, 8_000_000, half, 4_000_005),
            (5, 1_000_000, WRITE_SIZE, 1_000_005),
            (5, 4_000_000, WRITE_SIZE, 4_000_005),
            (5, 8_000_000, WRITE_SIZE, 8_000_005),
        ];
        let mut f = Fixture::new();
        assert_eq!(NO_TIMESTAMP, f.buffer.current_time());
        for (first_time, duration, consume_bytes, expected_time) in tests {
            let mut buffer = DataBuffer::copy_from(&f.data[..WRITE_SIZE]);
            buffer.set_timestamp(TimeDelta::from_micros(first_time));
            buffer.set_duration(TimeDelta::from_micros(duration));
            let buffer = Rc::new(buffer);
            f.buffer.append_buffer(&buffer);
            assert!(f.buffer.seek(consume_bytes as isize));
            let actual = f.buffer.current_time();
            assert_eq!(TimeDelta::from_micros(expected_time), actual);
            f.buffer.clear();
        }
    }
}
