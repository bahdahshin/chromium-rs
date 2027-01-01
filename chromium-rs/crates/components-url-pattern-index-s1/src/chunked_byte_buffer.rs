// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/speech/chunked_byte_buffer.h and .cc.
//
// A chunk is a sequence of bytes preceded by a 4-byte big-endian header that
// holds its length. Data can be appended with no regard to chunk boundaries,
// but a chunk is only returned once all of its content is in the buffer.
// Empty chunks (header 00 00 00 00) are allowed and are returned as empty
// vectors.

use std::cmp::min;
use std::collections::VecDeque;

/// The length of a chunk header in bytes.
const HEADER_LENGTH: usize = std::mem::size_of::<u32>();

/// One chunk that is being received, or is complete.
#[derive(Debug, Default)]
struct Chunk {
    /// The header bytes received so far. Complete once it has 4 bytes.
    header: Vec<u8>,
    /// The content bytes received so far.
    content: Vec<u8>,
}

impl Chunk {
    fn new() -> Self {
        Self::default()
    }

    /// Returns the content length that the complete header announces.
    ///
    /// The content is not allocated up front from this value: a damaged
    /// header must not decide how much memory is used.
    fn expected_content_length(&self) -> usize {
        match self.header.as_slice() {
            &[a, b, c, d] => u32::from_be_bytes([a, b, c, d]) as usize,
            _ => 0,
        }
    }
}

/// A buffer of length-prefixed chunks that are filled by `append` and read
/// in FIFO order by `pop_chunk`.
#[derive(Debug)]
pub struct ChunkedByteBuffer {
    chunks: VecDeque<Chunk>,
    partial_chunk: Chunk,
    total_bytes_stored: usize,
}

impl Default for ChunkedByteBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkedByteBuffer {
    /// Creates an empty buffer.
    pub fn new() -> Self {
        Self {
            chunks: VecDeque::new(),
            partial_chunk: Chunk::new(),
            total_bytes_stored: 0,
        }
    }

    /// Appends `data` to the buffer. Complete chunks are moved to the queue.
    pub fn append(&mut self, data: &[u8]) {
        let mut rest = data;
        while !rest.is_empty() {
            let partial = &mut self.partial_chunk;
            if partial.header.len() < HEADER_LENGTH {
                let bytes_to_complete_header = HEADER_LENGTH - partial.header.len();
                let insert_length = min(bytes_to_complete_header, rest.len());
                let header_completed = rest.len() >= bytes_to_complete_header;
                let (taken, tail) = rest.split_at(insert_length);
                partial.header.extend_from_slice(taken);
                rest = tail;
                if header_completed && partial.expected_content_length() == 0 {
                    // Zero-byte chunks are complete as soon as the header is.
                    self.chunks
                        .push_back(std::mem::replace(&mut self.partial_chunk, Chunk::new()));
                }
            } else {
                let bytes_to_complete_chunk = partial
                    .expected_content_length()
                    .saturating_sub(partial.content.len());
                let insert_length = min(bytes_to_complete_chunk, rest.len());
                let content_completed = rest.len() >= bytes_to_complete_chunk;
                let (taken, tail) = rest.split_at(insert_length);
                partial.content.extend_from_slice(taken);
                rest = tail;
                if content_completed {
                    self.chunks
                        .push_back(std::mem::replace(&mut self.partial_chunk, Chunk::new()));
                }
            }
        }
        self.total_bytes_stored += data.len();
    }

    /// Returns whether one or more complete chunks are available.
    pub fn has_chunks(&self) -> bool {
        !self.chunks.is_empty()
    }

    /// Removes the first complete chunk and returns its content, or `None` if
    /// no complete chunk is available.
    pub fn pop_chunk(&mut self) -> Option<Vec<u8>> {
        let chunk = self.chunks.pop_front()?;
        self.total_bytes_stored = self
            .total_bytes_stored
            .saturating_sub(chunk.content.len())
            .saturating_sub(HEADER_LENGTH);
        Some(chunk.content)
    }

    /// Removes all content from the buffer.
    pub fn clear(&mut self) {
        self.chunks.clear();
        self.partial_chunk = Chunk::new();
        self.total_bytes_stored = 0;
    }

    /// Returns the number of raw bytes, including headers, that are stored.
    pub fn get_total_length(&self) -> usize {
        self.total_bytes_stored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_test() {
        let mut buffer = ChunkedByteBuffer::new();
        let chunks: [u8; 19] = [
            0x00, 0x00, 0x00, 0x04, 0x01, 0x02, 0x03, 0x04, // Chunk 1: 4 bytes
            0x00, 0x00, 0x00, 0x02, 0x05, 0x06, // Chunk 2: 2 bytes
            0x00, 0x00, 0x00, 0x01, 0x07, // Chunk 3: 1 bytes
        ];

        assert_eq!(0, buffer.get_total_length());
        assert!(!buffer.has_chunks());

        // Append partially chunk 1.
        buffer.append(&chunks[0..2]);
        assert_eq!(2, buffer.get_total_length());
        assert!(!buffer.has_chunks());

        // Complete chunk 1.
        buffer.append(&chunks[2..8]);
        assert_eq!(8, buffer.get_total_length());
        assert!(buffer.has_chunks());

        // Append fully chunk 2.
        buffer.append(&chunks[8..14]);
        assert_eq!(14, buffer.get_total_length());
        assert!(buffer.has_chunks());

        // Remove and check chunk 1.
        let chunk = buffer.pop_chunk();
        assert_eq!(Some(vec![0x01, 0x02, 0x03, 0x04]), chunk);
        assert_eq!(6, buffer.get_total_length());
        assert!(buffer.has_chunks());

        // Read and check chunk 2.
        let chunk = buffer.pop_chunk();
        assert_eq!(Some(vec![0x05, 0x06]), chunk);
        assert_eq!(0, buffer.get_total_length());
        assert!(!buffer.has_chunks());

        // Append fully chunk 3.
        buffer.append(&chunks[14..19]);
        assert_eq!(5, buffer.get_total_length());

        // Remove and check chunk 3.
        let chunk = buffer.pop_chunk();
        assert_eq!(Some(vec![0x07]), chunk);
        assert_eq!(0, buffer.get_total_length());
        assert!(!buffer.has_chunks());
    }

    #[test]
    fn pop_from_empty_buffer_is_none() {
        let mut buffer = ChunkedByteBuffer::new();
        assert_eq!(None, buffer.pop_chunk());
    }

    #[test]
    fn zero_byte_chunk_is_complete_with_its_header() {
        let mut buffer = ChunkedByteBuffer::new();
        buffer.append(&[0x00, 0x00, 0x00, 0x00]);
        assert!(buffer.has_chunks());
        assert_eq!(4, buffer.get_total_length());
        assert_eq!(Some(Vec::new()), buffer.pop_chunk());
        assert_eq!(0, buffer.get_total_length());
    }

    #[test]
    fn clear_drops_partial_and_complete_chunks() {
        let mut buffer = ChunkedByteBuffer::new();
        buffer.append(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x09]);
        assert!(buffer.has_chunks());
        buffer.clear();
        assert!(!buffer.has_chunks());
        assert_eq!(0, buffer.get_total_length());
        buffer.append(&[0x00, 0x00, 0x00, 0x01, 0x05]);
        assert_eq!(Some(vec![0x05]), buffer.pop_chunk());
    }

    #[test]
    fn bytes_that_are_not_utf8_are_kept() {
        let mut buffer = ChunkedByteBuffer::new();
        buffer.append(&[0x00, 0x00, 0x00, 0x03, 0xFF, 0xC3, 0x00]);
        assert_eq!(Some(vec![0xFF, 0xC3, 0x00]), buffer.pop_chunk());
    }
}
