// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/loader/chunk_stream.h`: data that arrives in chunks of `N`
//! bytes, with a record of which chunks are present.
//!
//! The C++ `gfx::Range` holds `uint32_t` bounds. Where a position does not fit
//! in them, the C++ CHECKs, and this port answers "not available" or ignores
//! the chunk, as documented on each method.

use ui_gfx_s1::range::Range;

use super::range_set::RangeSet;

/// The range from `start` to `end`, or `None` if a bound does not fit in the
/// 32-bit bounds of `gfx::Range`.
fn range_of(start: usize, end: usize) -> Option<Range> {
    Range::try_new(start, end)
}

/// Collects chunks of `N` bytes into one data stream. A client checks whether
/// the data in a range is available, and gets the chunks that are missing.
#[derive(Debug)]
pub struct ChunkStream<const N: usize> {
    data: Vec<Option<Box<[u8; N]>>>,
    eof_pos: usize,
    filled_chunks: RangeSet,
    filled_chunks_count: usize,
}

impl<const N: usize> Default for ChunkStream<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> ChunkStream<N> {
    /// The size of a chunk in bytes.
    pub const CHUNK_SIZE: usize = N;

    /// An empty stream with no known end.
    pub fn new() -> Self {
        const { assert!(N > 0, "a chunk has at least one byte") };
        Self {
            data: Vec::new(),
            eof_pos: 0,
            filled_chunks: RangeSet::new(),
            filled_chunks_count: 0,
        }
    }

    /// Stores the data of chunk `chunk_index`. Does nothing if `data` is
    /// `None`. If the chunk index is too large for a 32-bit range, nothing is
    /// stored either.
    pub fn set_chunk_data(&mut self, chunk_index: usize, data: Option<Box<[u8; N]>>) {
        let Some(data) = data else {
            return;
        };
        let Some(chunk_range) = range_of(chunk_index, chunk_index.saturating_add(1)) else {
            return;
        };
        if chunk_index >= self.data.len() {
            self.data.resize(chunk_index + 1, None);
        }
        if let Some(slot) = self.data.get_mut(chunk_index) {
            if slot.is_none() {
                self.filled_chunks_count += 1;
            }
            *slot = Some(data);
        }
        self.filled_chunks.union_range(&chunk_range);
    }

    /// Copies the bytes of `range` into `buffer`. Returns `false`, and leaves
    /// `buffer` as it was, if the range is not available or `buffer` is
    /// shorter than the range. An empty range succeeds without data.
    pub fn read_data(&self, range: &Range, buffer: &mut [u8]) -> bool {
        if !self.is_range_available(range) {
            return false;
        }
        if buffer.len() < range.length() {
            return false;
        }
        let mut start = range.start();
        let end = range.end();
        let mut buffer = buffer;
        while start != end {
            let chunk_start = start % N;
            let Some(source) = self
                .data
                .get(self.get_chunk_index(start))
                .and_then(|chunk| chunk.as_deref())
            else {
                return false;
            };
            let len = (N - chunk_start).min(end - start);
            let Some(source) = source.get(chunk_start..chunk_start + len) else {
                return false;
            };
            let Some((head, tail)) = buffer.split_at_mut_checked(len) else {
                return false;
            };
            head.copy_from_slice(source);
            buffer = tail;
            start += len;
        }
        true
    }

    /// The index of the chunk that holds byte `offset`.
    pub fn get_chunk_index(&self, offset: usize) -> usize {
        offset / N
    }

    /// The chunks that cover `size` bytes from `offset`. `None` if a chunk
    /// index does not fit in 32 bits.
    pub fn get_chunks_range(&self, offset: usize, size: usize) -> Option<Range> {
        range_of(
            self.get_chunk_index(offset),
            self.get_chunk_end(offset.saturating_add(size)),
        )
    }

    /// True if all bytes of `range` are present. A reversed range, or a range
    /// that ends after the known end of the stream, is never available. A
    /// range whose chunks do not fit in 32 bits is not available either.
    pub fn is_range_available(&self, range: &Range) -> bool {
        if !range.is_valid()
            || range.is_reversed()
            || (self.eof_pos > 0 && self.eof_pos < range.end())
        {
            return false;
        }
        if range.is_empty() {
            return true;
        }
        let Some(chunks_range) = range_of(
            self.get_chunk_index(range.start()),
            self.get_chunk_end(range.end()),
        ) else {
            return false;
        };
        self.filled_chunks.contains_range(&chunks_range)
    }

    /// True if chunk `chunk_index` is present. An index that does not fit in
    /// 32 bits is never present.
    pub fn is_chunk_available(&self, chunk_index: usize) -> bool {
        u32::try_from(chunk_index).is_ok_and(|point| self.filled_chunks.contains_point(point))
    }

    /// Sets the known length of the stream. Zero means the length is unknown.
    pub fn set_eof_pos(&mut self, eof_pos: usize) {
        self.eof_pos = eof_pos;
    }

    /// The known length of the stream, or zero if it is unknown.
    pub fn eof_pos(&self) -> usize {
        self.eof_pos
    }

    /// The chunks that are present, as ranges of chunk indices.
    pub fn filled_chunks(&self) -> &RangeSet {
        &self.filled_chunks
    }

    /// True if the length is known and all of it is present.
    pub fn is_complete(&self) -> bool {
        self.eof_pos > 0
            && range_of(0, self.eof_pos).is_some_and(|range| self.is_range_available(&range))
    }

    /// True if `chunk_index` may exist: either the length is unknown, or the
    /// chunk starts before the end of the stream.
    pub fn is_valid_chunk_index(&self, chunk_index: usize) -> bool {
        self.eof_pos == 0
            || self
                .eof_pos
                .checked_sub(1)
                .is_some_and(|last| chunk_index <= self.get_chunk_index(last))
    }

    /// Removes all data and resets the length.
    pub fn clear(&mut self) {
        self.data.clear();
        self.eof_pos = 0;
        self.filled_chunks.clear();
        self.filled_chunks_count = 0;
    }

    /// The number of chunks that have data.
    pub fn filled_chunks_count(&self) -> usize {
        self.filled_chunks_count
    }

    /// The number of chunks in the known length of the stream.
    pub fn total_chunks_count(&self) -> usize {
        self.get_chunk_end(self.eof_pos)
    }

    /// The number of chunks needed to hold `offset` bytes.
    fn get_chunk_end(&self, offset: usize) -> usize {
        offset.div_ceil(N)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestChunkStream = ChunkStream<10>;

    fn create_chunk_data() -> Box<[u8; 10]> {
        Box::new([0u8; 10])
    }

    /// Creates a chunk and populates it with incrementing values starting from
    /// `start_value`.
    fn create_and_fill_chunk_data(start_value: u8) -> Box<[u8; 10]> {
        let mut chunk = create_chunk_data();
        let mut value = start_value;
        for byte in chunk.iter_mut() {
            *byte = value;
            value = value.wrapping_add(1);
        }
        chunk
    }

    fn r(start: usize, end: usize) -> Range {
        Range::try_new(start, end).expect("test bounds fit in 32 bits")
    }

    #[test]
    fn in_row() {
        let mut stream = TestChunkStream::new();
        assert!(!stream.is_complete());
        assert!(!stream.is_range_available(&r(0, 10)));
        stream.set_chunk_data(0, Some(create_chunk_data()));
        assert!(stream.is_range_available(&r(0, 10)));
        assert!(!stream.is_range_available(&r(0, 20)));
        stream.set_chunk_data(1, Some(create_chunk_data()));
        assert!(stream.is_range_available(&r(0, 20)));
        assert!(!stream.is_range_available(&r(0, 30)));
        stream.set_chunk_data(2, Some(create_chunk_data()));
        assert!(stream.is_range_available(&r(0, 30)));
        stream.set_eof_pos(25);
        assert!(!stream.is_range_available(&r(0, 30)));
        assert!(stream.is_range_available(&r(0, 25)));
        assert!(stream.is_complete());
    }

    #[test]
    fn in_back_row() {
        let mut stream = TestChunkStream::new();
        stream.set_eof_pos(25);
        assert!(!stream.is_complete());
        assert!(!stream.is_range_available(&r(20, 25)));
        stream.set_chunk_data(2, Some(create_chunk_data()));
        assert!(stream.is_range_available(&r(20, 25)));
        assert!(!stream.is_range_available(&r(10, 20)));
        stream.set_chunk_data(1, Some(create_chunk_data()));
        assert!(stream.is_range_available(&r(10, 20)));
        assert!(!stream.is_range_available(&r(0, 10)));
        stream.set_chunk_data(0, Some(create_chunk_data()));
        assert!(stream.is_range_available(&r(0, 10)));
        assert!(stream.is_complete());
    }

    #[test]
    fn fill_gap() {
        let mut stream = TestChunkStream::new();
        stream.set_eof_pos(25);
        assert!(!stream.is_complete());
        stream.set_chunk_data(0, Some(create_chunk_data()));
        stream.set_chunk_data(2, Some(create_chunk_data()));
        assert!(stream.is_range_available(&r(0, 10)));
        assert!(stream.is_range_available(&r(20, 25)));
        assert!(!stream.is_range_available(&r(0, 25)));
        stream.set_chunk_data(1, Some(create_chunk_data()));
        assert!(stream.is_range_available(&r(0, 25)));
        assert!(stream.is_complete());
    }

    #[test]
    fn read_with_insufficient_buffer() {
        let mut stream = TestChunkStream::new();
        stream.set_eof_pos(25);
        stream.set_chunk_data(0, Some(create_chunk_data()));
        // Buffer is smaller than the requested range.
        let mut small_buffer = [0xFFu8; 5];
        assert!(!stream.read_data(&r(0, 10), &mut small_buffer));
        // Verify buffer wasn't modified.
        assert_eq!([0xFFu8; 5], small_buffer);
    }

    #[test]
    fn read_empty_range() {
        let stream = TestChunkStream::new();
        let mut buffer = [0xFFu8; 10];
        // Empty range should succeed without requiring data.
        assert!(stream.read_data(&r(0, 0), &mut buffer));
        // Verify buffer wasn't modified.
        assert_eq!([0xFFu8; 10], buffer);
    }

    #[test]
    fn read() {
        let mut stream = TestChunkStream::new();
        stream.set_eof_pos(25);
        let start_value: u8 = 34;
        stream.set_chunk_data(0, Some(create_and_fill_chunk_data(start_value)));
        stream.set_chunk_data(
            2,
            Some(create_and_fill_chunk_data(
                start_value + 2 * TestChunkStream::CHUNK_SIZE as u8,
            )),
        );
        stream.set_chunk_data(
            1,
            Some(create_and_fill_chunk_data(
                start_value + TestChunkStream::CHUNK_SIZE as u8,
            )),
        );
        let mut result_data = [0u8; 25];
        assert!(stream.read_data(&r(0, 25), &mut result_data));
        for (offset, byte) in result_data.into_iter().enumerate() {
            assert_eq!(start_value.wrapping_add(offset as u8), byte);
        }
    }

    #[test]
    fn read_checks_bytes_across_chunks_and_partial_ranges() {
        let mut stream = TestChunkStream::new();
        stream.set_eof_pos(25);
        stream.set_chunk_data(0, Some(create_and_fill_chunk_data(0)));
        stream.set_chunk_data(1, Some(create_and_fill_chunk_data(10)));
        stream.set_chunk_data(2, Some(create_and_fill_chunk_data(20)));
        // A range that starts in the middle of the first chunk and ends in the
        // middle of the last one.
        let mut buffer = [0u8; 8];
        assert!(stream.read_data(&r(7, 15), &mut buffer));
        assert_eq!([7, 8, 9, 10, 11, 12, 13, 14], buffer);
        // A buffer longer than the range fills only the front of it.
        let mut long_buffer = [0xEEu8; 12];
        assert!(stream.read_data(&r(20, 25), &mut long_buffer));
        assert_eq!(
            [20, 21, 22, 23, 24, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE],
            long_buffer
        );
    }

    #[test]
    fn chunk_counts_and_valid_indices() {
        let mut stream = TestChunkStream::new();
        assert_eq!(0, stream.total_chunks_count());
        assert!(stream.is_valid_chunk_index(1000));
        stream.set_eof_pos(25);
        assert_eq!(3, stream.total_chunks_count());
        assert!(stream.is_valid_chunk_index(2));
        assert!(!stream.is_valid_chunk_index(3));
        stream.set_chunk_data(1, Some(create_chunk_data()));
        stream.set_chunk_data(1, Some(create_chunk_data()));
        assert_eq!(1, stream.filled_chunks_count());
        assert!(stream.is_chunk_available(1));
        assert!(!stream.is_chunk_available(0));
        stream.clear();
        assert_eq!(0, stream.eof_pos());
        assert_eq!(0, stream.filled_chunks_count());
        assert!(stream.filled_chunks().is_empty());
    }

    #[test]
    fn get_chunks_range() {
        let stream = TestChunkStream::new();
        assert_eq!(Some(r(1, 3)), stream.get_chunks_range(10, 11));
        assert_eq!(Some(r(0, 1)), stream.get_chunks_range(0, 1));
        assert_eq!(Some(r(0, 0)), stream.get_chunks_range(0, 0));
    }
}
