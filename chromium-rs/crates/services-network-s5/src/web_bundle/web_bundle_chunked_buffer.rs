// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/web_bundle/web_bundle_chunked_buffer.{h,cc}`.
//!
//! The buffer keeps the bytes as a list of chunks, each with the position of
//! its first byte. The chunks are shared with `Rc`, so a partial buffer can keep
//! some of them without copying.
//!
//! The C++ `mojo::DataPipeProducer::DataSource` is not in this crate. It is
//! the trait [`DataPipeDataSource`], with the same three methods.

use std::rc::Rc;

/// `MOJO_RESULT_OK`.
const MOJO_RESULT_OK: i32 = 0;
/// `MOJO_RESULT_OUT_OF_RANGE`.
pub const MOJO_RESULT_OUT_OF_RANGE: i32 = 11;

/// `mojo::DataPipeProducer::DataSource::ReadResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadResult {
    pub bytes_read: u64,
    pub result: i32,
}

impl Default for ReadResult {
    /// The C++ defaults: no bytes, and `MOJO_RESULT_OK`.
    fn default() -> Self {
        Self {
            bytes_read: 0,
            result: MOJO_RESULT_OK,
        }
    }
}

/// `mojo::DataPipeProducer::DataSource`: a source of bytes for a data pipe.
pub trait DataPipeDataSource {
    /// `GetLength()`.
    fn get_length(&self) -> u64;
    /// `MayInspectReadBuffer()`.
    fn may_inspect_read_buffer(&self) -> bool;
    /// `Read(offset, buffer)`.
    fn read(&self, offset: u64, buffer: &mut [u8]) -> ReadResult;
}

/// `WebBundleChunkedBuffer::Chunk`: some bytes, and the position of the first
/// one.
#[derive(Clone, Debug)]
pub struct Chunk {
    start_pos: u64,
    bytes: Rc<[u8]>,
}

impl Chunk {
    /// `Chunk(uint64_t start_pos, scoped_refptr<const RefCountedBytes> bytes)`.
    ///
    /// # Panics
    ///
    /// Panics if the end of the chunk does not fit in a `u64` (the C++ `CHECK`).
    pub fn new(start_pos: u64, bytes: Rc<[u8]>) -> Self {
        debug_assert!(!bytes.is_empty());
        assert!(start_pos.checked_add(bytes.len() as u64).is_some());
        Self { start_pos, bytes }
    }

    /// `start_pos()`.
    pub fn start_pos(&self) -> u64 {
        self.start_pos
    }

    /// `end_pos()`: the position after the last byte.
    pub fn end_pos(&self) -> u64 {
        self.start_pos + self.bytes.len() as u64
    }

    /// `size()`.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// The bytes of the chunk. The C++ `begin()` and `end()` give the same
    /// range.
    pub fn data(&self) -> &[u8] {
        &self.bytes
    }
}

/// `network::WebBundleChunkedBuffer`.
#[derive(Clone, Debug, Default)]
pub struct WebBundleChunkedBuffer {
    chunks: Vec<Chunk>,
}

/// The data source of `CreateDataSource`: reads a part of a buffer that the
/// data pipe has taken over.
struct ChunkedBufferDataSource {
    buffer: Box<WebBundleChunkedBuffer>,
    offset: u64,
    length: u64,
}

impl DataPipeDataSource for ChunkedBufferDataSource {
    fn get_length(&self) -> u64 {
        self.length
    }

    fn may_inspect_read_buffer(&self) -> bool {
        false
    }

    fn read(&self, offset: u64, buffer: &mut [u8]) -> ReadResult {
        let mut result = ReadResult::default();
        if offset >= self.length {
            result.result = MOJO_RESULT_OUT_OF_RANGE;
            return result;
        }
        let read_start = self.offset + offset;
        let len = std::cmp::min(self.length - offset, buffer.len() as u64);
        let Ok(len) = usize::try_from(len) else {
            return result;
        };
        if let Some(out) = buffer.get_mut(..len) {
            result.bytes_read = self.buffer.read_data(read_start, out);
        }
        result
    }
}

impl WebBundleChunkedBuffer {
    /// `WebBundleChunkedBuffer()`: an empty buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// `WebBundleChunkedBuffer(ChunkVector chunks)`.
    fn from_chunks(chunks: Vec<Chunk>) -> Self {
        Self { chunks }
    }

    /// `Append(span<const uint8_t> data)`: adds `data` as one chunk. Empty
    /// data adds nothing.
    pub fn append(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let bytes: Rc<[u8]> = Rc::from(data);
        self.chunks.push(Chunk::new(self.end_pos(), bytes));
    }

    /// `GetAvailableLength(offset, max_length)`: the number of bytes after
    /// `offset`, at most `max_length`.
    pub fn get_available_length(&self, offset: u64, max_length: u64) -> u64 {
        if offset < self.start_pos() {
            return 0;
        }
        if self.end_pos() <= offset {
            return 0;
        }
        std::cmp::min(max_length, self.end_pos() - offset)
    }

    /// `ContainsAll(offset, length)`: whether every byte of
    /// `[offset, offset + length)` is in the buffer. True for `length == 0`.
    pub fn contains_all(&self, offset: u64, length: u64) -> bool {
        debug_assert!(offset.checked_add(length).is_some());
        if length == 0 {
            return true;
        }
        if offset < self.start_pos() {
            return false;
        }
        // The C++ sum wraps on overflow, which the DCHECK above excludes.
        if offset.wrapping_add(length) > self.end_pos() {
            return false;
        }
        true
    }

    /// `ReadData(offset, out)`: copies the bytes after `offset` into `out`.
    /// Returns the number of bytes copied.
    #[must_use]
    pub fn read_data(&self, offset: u64, out: &mut [u8]) -> u64 {
        let length = self.get_available_length(offset, out.len() as u64);
        if length == 0 {
            return 0;
        }
        let Some(mut index) = self.find_chunk(offset) else {
            return 0;
        };
        let mut out = out;
        let mut written: u64 = 0;
        while length > written {
            let Some(chunk) = self.chunks.get(index) else {
                break;
            };
            let offset_in_chunk = offset + written - chunk.start_pos();
            let length_in_chunk =
                std::cmp::min(chunk.size() as u64 - offset_in_chunk, length - written);
            let (Ok(checked_offset), Ok(checked_length)) = (
                usize::try_from(offset_in_chunk),
                usize::try_from(length_in_chunk),
            ) else {
                break;
            };
            let Some(source) = chunk
                .data()
                .get(checked_offset..checked_offset + checked_length)
            else {
                break;
            };
            let Some(destination) = out.get_mut(..checked_length) else {
                break;
            };
            destination.copy_from_slice(source);
            out = out.get_mut(checked_length..).unwrap_or(&mut []);
            written += checked_length as u64;
            index += 1;
        }
        written
    }

    /// `CreateDataSource(offset, max_length)`: a data source for the bytes
    /// after `offset`, or `None` if there are none.
    pub fn create_data_source(
        &self,
        offset: u64,
        max_length: u64,
    ) -> Option<Box<dyn DataPipeDataSource>> {
        let length = self.get_available_length(offset, max_length);
        if length == 0 {
            return None;
        }
        Some(Box::new(ChunkedBufferDataSource {
            buffer: Box::new(self.create_partial_buffer(offset, length)),
            offset,
            length,
        }))
    }

    /// `size()`: the number of bytes in the buffer.
    pub fn size(&self) -> u64 {
        debug_assert!(self.end_pos() >= self.start_pos());
        self.end_pos() - self.start_pos()
    }

    /// `empty()`.
    fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// `start_pos()`: the position of the first byte, or 0 when empty.
    fn start_pos(&self) -> u64 {
        if self.is_empty() {
            return 0;
        }
        self.chunks.first().map_or(0, Chunk::start_pos)
    }

    /// `end_pos()`: the position after the last byte, or 0 when empty.
    fn end_pos(&self) -> u64 {
        if self.is_empty() {
            return 0;
        }
        self.chunks.last().map_or(0, Chunk::end_pos)
    }

    /// `FindChunk(pos)`: the index of the chunk that holds the byte at `pos`,
    /// or `None` (the C++ `chunks_.end()`).
    fn find_chunk(&self, pos: u64) -> Option<usize> {
        let first = self.chunks.first()?;
        // `pos` is before everything.
        if pos < first.start_pos() {
            return None;
        }
        // As an optimization, check the last chunk first.
        let last = self.chunks.last()?;
        if last.start_pos() <= pos {
            if last.end_pos() <= pos {
                return None;
            }
            return Some(self.chunks.len() - 1);
        }
        // Binary search for the first chunk that ends after `pos`.
        let index = self.chunks.partition_point(|chunk| chunk.end_pos() <= pos);
        if index < self.chunks.len() {
            Some(index)
        } else {
            None
        }
    }

    /// `CreatePartialBuffer(offset, length)`: a buffer with the chunks that
    /// hold `[offset, offset + length)`.
    ///
    /// # Panics
    ///
    /// Panics if the range is not in the buffer (the C++ `CHECK`).
    fn create_partial_buffer(&self, offset: u64, length: u64) -> WebBundleChunkedBuffer {
        debug_assert!(self.contains_all(offset, length));
        let Some(start) = self.find_chunk(offset) else {
            panic!("CreatePartialBuffer: the offset is not in the buffer");
        };
        let end_of_range = offset.wrapping_add(length);
        let new_chunks: Vec<Chunk> = self
            .chunks
            .iter()
            .skip(start)
            .take_while(|chunk| chunk.start_pos() < end_of_range)
            .cloned()
            .collect();
        Self::from_chunks(new_chunks)
    }

    /// Test access: the chunks, in order.
    #[cfg(test)]
    fn chunks(&self) -> &[Chunk] {
        &self.chunks
    }
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::useless_vec
)]
mod tests {
    use super::*;

    const NUMERIC_10_CHARS: &[u8] = b"0123456789";
    const SMALL_ALPHABET_10_CHARS: &[u8] = b"abcdefghij";
    const LARGE_ALPHABET_10_CHARS: &[u8] = b"ABCDEFGHIJ";

    /// One read case: `offset` and `length` go to the calls, and the rest is
    /// the expected result.
    struct ReadTestCase {
        offset: u64,
        length: u64,
        expected_contains_all: bool,
        expected_available_length: u64,
        expected_read_result: &'static str,
    }

    fn run_basic_read_test(buffer: &WebBundleChunkedBuffer, test_case: &ReadTestCase) {
        assert_eq!(
            test_case.expected_contains_all,
            buffer.contains_all(test_case.offset, test_case.length),
            "offset: {} length: {}",
            test_case.offset,
            test_case.length
        );
        assert_eq!(
            test_case.expected_available_length,
            buffer.get_available_length(test_case.offset, test_case.length)
        );
        let mut data = vec![0_u8; test_case.length as usize];
        assert_eq!(
            test_case.expected_available_length,
            buffer.read_data(test_case.offset, &mut data)
        );
        let read_len = test_case.expected_available_length as usize;
        assert_eq!(
            test_case.expected_read_result.as_bytes(),
            data.get(..read_len).unwrap_or(&[])
        );
        if test_case.expected_available_length > 0 {
            let mut data = vec![0_u8; read_len];
            let source = buffer
                .create_data_source(test_case.offset, test_case.length)
                .expect("a data source for the available bytes");
            assert_eq!(test_case.expected_available_length, source.get_length());
            let result = source.read(0, &mut data);
            assert_eq!(MOJO_RESULT_OK, result.result);
            assert_eq!(test_case.expected_available_length, result.bytes_read);
            assert_eq!(test_case.expected_read_result.as_bytes(), &data[..]);
        }
    }

    #[test]
    fn chunk() {
        let data: &[u8] = b"Hello World!\0";
        let start_pos = 10;
        let chunk = Chunk::new(start_pos, Rc::from(data));
        assert_eq!(start_pos, chunk.start_pos());
        assert_eq!(start_pos + data.len() as u64, chunk.end_pos());
        assert_eq!(data.len(), chunk.size());
        assert_eq!(chunk.data(), data);
    }

    #[test]
    fn empty_buffer() {
        let mut buffer = WebBundleChunkedBuffer::new();
        assert!(buffer.is_empty());
        assert!(buffer.contains_all(0, 0));
        assert!(buffer.contains_all(10, 0));
        assert!(!buffer.contains_all(0, 10));
        assert!(!buffer.contains_all(10, 10));
        assert_eq!(0, buffer.get_available_length(0, 0));
        assert_eq!(0, buffer.get_available_length(0, 10));
        assert_eq!(0, buffer.get_available_length(10, 10));
        assert!(buffer.create_data_source(0, 0).is_none());
        assert!(buffer.create_data_source(0, 10).is_none());
        assert!(buffer.create_data_source(10, 10).is_none());
        let mut data = [0_u8; 10];
        assert_eq!(0, buffer.read_data(0, &mut data));
        assert_eq!(0, buffer.read_data(10, &mut data));
        // Appending 0 bytes does nothing.
        buffer.append(&[]);
        assert!(buffer.is_empty());
    }

    #[test]
    fn read_test_one_chunk() {
        let mut buffer = WebBundleChunkedBuffer::new();
        buffer.append(NUMERIC_10_CHARS);
        let test_cases = [
            ReadTestCase {
                offset: 0,
                length: 0,
                expected_contains_all: true,
                expected_available_length: 0,
                expected_read_result: "",
            },
            ReadTestCase {
                offset: 0,
                length: 10,
                expected_contains_all: true,
                expected_available_length: 10,
                expected_read_result: "0123456789",
            },
            ReadTestCase {
                offset: 0,
                length: 11,
                expected_contains_all: false,
                expected_available_length: 10,
                expected_read_result: "0123456789",
            },
            ReadTestCase {
                offset: 1,
                length: 0,
                expected_contains_all: true,
                expected_available_length: 0,
                expected_read_result: "",
            },
            ReadTestCase {
                offset: 1,
                length: 9,
                expected_contains_all: true,
                expected_available_length: 9,
                expected_read_result: "123456789",
            },
            ReadTestCase {
                offset: 1,
                length: 10,
                expected_contains_all: false,
                expected_available_length: 9,
                expected_read_result: "123456789",
            },
            ReadTestCase {
                offset: 5,
                length: 5,
                expected_contains_all: true,
                expected_available_length: 5,
                expected_read_result: "56789",
            },
            ReadTestCase {
                offset: 5,
                length: 6,
                expected_contains_all: false,
                expected_available_length: 5,
                expected_read_result: "56789",
            },
            ReadTestCase {
                offset: 9,
                length: 1,
                expected_contains_all: true,
                expected_available_length: 1,
                expected_read_result: "9",
            },
            ReadTestCase {
                offset: 9,
                length: 2,
                expected_contains_all: false,
                expected_available_length: 1,
                expected_read_result: "9",
            },
            ReadTestCase {
                offset: 10,
                length: 1,
                expected_contains_all: false,
                expected_available_length: 0,
                expected_read_result: "",
            },
        ];
        for test_case in &test_cases {
            run_basic_read_test(&buffer, test_case);
        }
    }

    #[test]
    fn read_test_multiple_chunks() {
        let mut buffer = WebBundleChunkedBuffer::new();
        buffer.append(NUMERIC_10_CHARS);
        buffer.append(SMALL_ALPHABET_10_CHARS);
        buffer.append(LARGE_ALPHABET_10_CHARS);
        let test_cases1 = [
            ReadTestCase {
                offset: 0,
                length: 0,
                expected_contains_all: true,
                expected_available_length: 0,
                expected_read_result: "",
            },
            ReadTestCase {
                offset: 0,
                length: 10,
                expected_contains_all: true,
                expected_available_length: 10,
                expected_read_result: "0123456789",
            },
            ReadTestCase {
                offset: 0,
                length: 11,
                expected_contains_all: true,
                expected_available_length: 11,
                expected_read_result: "0123456789a",
            },
            ReadTestCase {
                offset: 0,
                length: 20,
                expected_contains_all: true,
                expected_available_length: 20,
                expected_read_result: "0123456789abcdefghij",
            },
            ReadTestCase {
                offset: 0,
                length: 21,
                expected_contains_all: true,
                expected_available_length: 21,
                expected_read_result: "0123456789abcdefghijA",
            },
            ReadTestCase {
                offset: 0,
                length: 30,
                expected_contains_all: true,
                expected_available_length: 30,
                expected_read_result: "0123456789abcdefghijABCDEFGHIJ",
            },
            ReadTestCase {
                offset: 0,
                length: 31,
                expected_contains_all: false,
                expected_available_length: 30,
                expected_read_result: "0123456789abcdefghijABCDEFGHIJ",
            },
            ReadTestCase {
                offset: 1,
                length: 0,
                expected_contains_all: true,
                expected_available_length: 0,
                expected_read_result: "",
            },
            ReadTestCase {
                offset: 1,
                length: 9,
                expected_contains_all: true,
                expected_available_length: 9,
                expected_read_result: "123456789",
            },
            ReadTestCase {
                offset: 1,
                length: 10,
                expected_contains_all: true,
                expected_available_length: 10,
                expected_read_result: "123456789a",
            },
            ReadTestCase {
                offset: 1,
                length: 19,
                expected_contains_all: true,
                expected_available_length: 19,
                expected_read_result: "123456789abcdefghij",
            },
            ReadTestCase {
                offset: 1,
                length: 20,
                expected_contains_all: true,
                expected_available_length: 20,
                expected_read_result: "123456789abcdefghijA",
            },
            ReadTestCase {
                offset: 1,
                length: 29,
                expected_contains_all: true,
                expected_available_length: 29,
                expected_read_result: "123456789abcdefghijABCDEFGHIJ",
            },
            ReadTestCase {
                offset: 1,
                length: 30,
                expected_contains_all: false,
                expected_available_length: 29,
                expected_read_result: "123456789abcdefghijABCDEFGHIJ",
            },
            ReadTestCase {
                offset: 13,
                length: 3,
                expected_contains_all: true,
                expected_available_length: 3,
                expected_read_result: "def",
            },
            ReadTestCase {
                offset: 13,
                length: 10,
                expected_contains_all: true,
                expected_available_length: 10,
                expected_read_result: "defghijABC",
            },
            ReadTestCase {
                offset: 13,
                length: 30,
                expected_contains_all: false,
                expected_available_length: 17,
                expected_read_result: "defghijABCDEFGHIJ",
            },
            ReadTestCase {
                offset: 29,
                length: 10,
                expected_contains_all: false,
                expected_available_length: 1,
                expected_read_result: "J",
            },
            ReadTestCase {
                offset: 30,
                length: 10,
                expected_contains_all: false,
                expected_available_length: 0,
                expected_read_result: "",
            },
        ];
        for test_case in &test_cases1 {
            run_basic_read_test(&buffer, test_case);
        }
        // Append many chunks to trigger the binary search in find_chunk.
        for _ in 0..50 {
            buffer.append(NUMERIC_10_CHARS);
            buffer.append(SMALL_ALPHABET_10_CHARS);
            buffer.append(LARGE_ALPHABET_10_CHARS);
        }
        let test_cases2 = [
            ReadTestCase {
                offset: 30 * 3 + 5,
                length: 30,
                expected_contains_all: true,
                expected_available_length: 30,
                expected_read_result: "56789abcdefghijABCDEFGHIJ01234",
            },
            ReadTestCase {
                offset: 30 * 9 + 8,
                length: 20,
                expected_contains_all: true,
                expected_available_length: 20,
                expected_read_result: "89abcdefghijABCDEFGH",
            },
        ];
        for test_case in &test_cases2 {
            run_basic_read_test(&buffer, test_case);
        }
    }

    #[test]
    fn partial_buffer() {
        let mut buffer = WebBundleChunkedBuffer::new();
        buffer.append(NUMERIC_10_CHARS);
        buffer.append(SMALL_ALPHABET_10_CHARS);
        buffer.append(LARGE_ALPHABET_10_CHARS);
        // 0123456789 abcdefghij ABCDEFGHIJ
        //  ~~~~~~
        let partial = buffer.create_partial_buffer(1, 5);
        assert_eq!(1, partial.chunks().len());
        assert_eq!(0, partial.chunks()[0].start_pos());
        // 0123456789 abcdefghij ABCDEFGHIJ
        //      ~~~~~
        let partial = buffer.create_partial_buffer(5, 5);
        assert_eq!(1, partial.chunks().len());
        assert_eq!(0, partial.chunks()[0].start_pos());
        // 0123456789 abcdefghij ABCDEFGHIJ
        //      ~~~~~ ~
        let partial = buffer.create_partial_buffer(5, 6);
        assert_eq!(2, partial.chunks().len());
        assert_eq!(0, partial.chunks()[0].start_pos());
        assert_eq!(10, partial.chunks()[1].start_pos());
        // 0123456789 abcdefghij ABCDEFGHIJ
        //              ~~~~~~~~
        let partial = buffer.create_partial_buffer(12, 8);
        assert_eq!(1, partial.chunks().len());
        assert_eq!(10, partial.chunks()[0].start_pos());
        // 0123456789 abcdefghij ABCDEFGHIJ
        //              ~~~~~~~~ ~
        let partial = buffer.create_partial_buffer(12, 9);
        assert_eq!(2, partial.chunks().len());
        assert_eq!(10, partial.chunks()[0].start_pos());
        assert_eq!(20, partial.chunks()[1].start_pos());
        // 0123456789 abcdefghij ABCDEFGHIJ
        //              ~~~~~~~~ ~~~~~~~
        let partial = buffer.create_partial_buffer(12, 15);
        assert_eq!(2, partial.chunks().len());
        assert_eq!(10, partial.chunks()[0].start_pos());
        assert_eq!(20, partial.chunks()[1].start_pos());
        let test_cases = [
            ReadTestCase {
                offset: 9,
                length: 10,
                expected_contains_all: false,
                expected_available_length: 0,
                expected_read_result: "",
            },
            ReadTestCase {
                offset: 10,
                length: 10,
                expected_contains_all: true,
                expected_available_length: 10,
                expected_read_result: "abcdefghij",
            },
            ReadTestCase {
                offset: 10,
                length: 11,
                expected_contains_all: true,
                expected_available_length: 11,
                expected_read_result: "abcdefghijA",
            },
            ReadTestCase {
                offset: 10,
                length: 19,
                expected_contains_all: true,
                expected_available_length: 19,
                expected_read_result: "abcdefghijABCDEFGHI",
            },
            ReadTestCase {
                offset: 10,
                length: 20,
                expected_contains_all: true,
                expected_available_length: 20,
                expected_read_result: "abcdefghijABCDEFGHIJ",
            },
            ReadTestCase {
                offset: 10,
                length: 21,
                expected_contains_all: false,
                expected_available_length: 20,
                expected_read_result: "abcdefghijABCDEFGHIJ",
            },
        ];
        for test_case in &test_cases {
            run_basic_read_test(&partial, test_case);
        }
    }

    #[test]
    fn find_chunk() {
        let mut buffer = WebBundleChunkedBuffer::new();
        // find_chunk() finds nothing when empty.
        assert_eq!(None, buffer.find_chunk(0));
        assert_eq!(None, buffer.find_chunk(1));
        // Append many chunks to trigger the binary search in find_chunk.
        for _ in 0..50 {
            buffer.append(NUMERIC_10_CHARS);
        }
        // The 50 chunks cover [0, 500). Past the end, nothing is found.
        for i in 0..510_u64 {
            let expected = if i < 500 {
                Some((i / 10) as usize)
            } else {
                None
            };
            assert_eq!(expected, buffer.find_chunk(i), "i: {i}");
        }
        // 0123456789 0123456789 0123456789 012...
        //                 ~~~~~ ~~~~~
        let partial = buffer.create_partial_buffer(15, 10);
        assert_eq!(None, partial.find_chunk(9));
        assert_eq!(Some(0), partial.find_chunk(10));
        assert_eq!(Some(0), partial.find_chunk(19));
        assert_eq!(Some(1), partial.find_chunk(20));
        assert_eq!(Some(1), partial.find_chunk(29));
        assert_eq!(None, partial.find_chunk(30));
    }

    #[test]
    fn data_source() {
        let mut buffer = WebBundleChunkedBuffer::new();
        buffer.append(NUMERIC_10_CHARS);
        buffer.append(SMALL_ALPHABET_10_CHARS);
        buffer.append(LARGE_ALPHABET_10_CHARS);
        buffer.append(NUMERIC_10_CHARS);
        // 0123456789 abcdefghij ABCDEFGHIJ 0123456789
        //                 ~~~~~ ~~
        let data_source = buffer.create_data_source(15, 7).expect("a data source");
        assert_eq!(7, data_source.get_length());
        // (offset, length, expected result, expected bytes read, expected data)
        let test_cases: [(u64, usize, i32, u64, &str); 8] = [
            (0, 6, MOJO_RESULT_OK, 6, "fghijAXXXX"),
            (0, 7, MOJO_RESULT_OK, 7, "fghijABXXX"),
            (0, 8, MOJO_RESULT_OK, 7, "fghijABXXX"),
            (3, 4, MOJO_RESULT_OK, 4, "ijABXXXXXX"),
            (3, 5, MOJO_RESULT_OK, 4, "ijABXXXXXX"),
            (6, 10, MOJO_RESULT_OK, 1, "BXXXXXXXXX"),
            (7, 10, MOJO_RESULT_OUT_OF_RANGE, 0, "XXXXXXXXXX"),
            (8, 10, MOJO_RESULT_OUT_OF_RANGE, 0, "XXXXXXXXXX"),
        ];
        for (offset, length, expected_result, expected_bytes_read, expected_data) in test_cases {
            let mut data = vec![b'X'; 10];
            let len = length.min(data.len());
            let result = data_source.read(offset, &mut data[..len]);
            assert_eq!(
                expected_result, result.result,
                "offset: {offset} length: {length}"
            );
            assert_eq!(expected_bytes_read, result.bytes_read);
            assert_eq!(expected_data.as_bytes(), &data[..]);
        }
    }
}
