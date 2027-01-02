// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/speech/audio_buffer.h` and `audio_buffer.cc`.
//!
//! [`AudioChunk`] is a reference counted block of audio bytes, and is shared
//! as `Arc<AudioChunk>`. [`AudioBuffer`] is a FIFO of chunks.
//!
//! The data of a chunk is kept as bytes, in native byte order. The 16-bit
//! sample accessors read and write those bytes, so no unaligned memory access
//! is needed.

use std::collections::VecDeque;
use std::sync::Arc;

/// `VerifyBytesPerSample`: the value must be 1, 2 or 4.
fn verify_bytes_per_sample(bytes_per_sample: i32) {
    assert!(
        matches!(bytes_per_sample, 1 | 2 | 4),
        "bytes_per_sample must be 1, 2 or 4"
    );
}

/// `AudioChunk`: a block of audio data with a fixed sample size.
///
/// The constructors that take a number of bytes check that the number is a
/// multiple of `bytes_per_sample`, as `CHECK_EQ` does in C++.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioChunk {
    data: Vec<u8>,
    bytes_per_sample: i32,
}

/// The 16-bit samples of a chunk that can be written, from
/// `AudioChunk::SamplesData16AsWriteableSpan`. Samples are read and written in
/// native byte order.
#[derive(Debug)]
pub struct Samples16Mut<'a> {
    bytes: &'a mut [u8],
}

impl Samples16Mut<'_> {
    /// Returns the number of samples.
    pub fn len(&self) -> usize {
        self.bytes.len() / 2
    }

    /// Returns true if there are no samples.
    pub fn is_empty(&self) -> bool {
        self.bytes.len() < 2
    }

    /// Returns the sample at `index`, or `None` if `index` is out of range.
    pub fn get(&self, index: usize) -> Option<i16> {
        let start = index.checked_mul(2)?;
        let bytes = self.bytes.get(start..start.checked_add(2)?)?;
        Some(i16::from_ne_bytes([*bytes.first()?, *bytes.get(1)?]))
    }

    /// Sets the sample at `index`. Returns false if `index` is out of range.
    pub fn set(&mut self, index: usize, value: i16) -> bool {
        let Some(start) = index.checked_mul(2) else {
            return false;
        };
        let Some(bytes) = start
            .checked_add(2)
            .and_then(|end| self.bytes.get_mut(start..end))
        else {
            return false;
        };
        for (dest, src) in bytes.iter_mut().zip(value.to_ne_bytes()) {
            *dest = src;
        }
        true
    }
}

impl AudioChunk {
    /// `AudioChunk(int bytes_per_sample)`: creates an empty chunk.
    ///
    /// # Panics
    ///
    /// Panics if `bytes_per_sample` is not 1, 2 or 4.
    pub fn new(bytes_per_sample: i32) -> Self {
        verify_bytes_per_sample(bytes_per_sample);
        Self {
            data: Vec::new(),
            bytes_per_sample,
        }
    }

    /// `AudioChunk(size_t length, int bytes_per_sample)`: creates a chunk of
    /// `length` bytes, initialized to zeros.
    ///
    /// # Panics
    ///
    /// Panics if `bytes_per_sample` is not 1, 2 or 4, or if `length` is not a
    /// multiple of it.
    pub fn with_length(length: usize, bytes_per_sample: i32) -> Self {
        verify_bytes_per_sample(bytes_per_sample);
        assert_eq!(length % bytes_per_sample_usize(bytes_per_sample), 0);
        Self {
            data: vec![0; length],
            bytes_per_sample,
        }
    }

    /// `AudioChunk(const uint8_t* data, size_t length, int bytes_per_sample)`:
    /// creates a chunk with a copy of `data`.
    ///
    /// # Panics
    ///
    /// Panics if `bytes_per_sample` is not 1, 2 or 4, or if the length of
    /// `data` is not a multiple of it.
    pub fn from_bytes(data: &[u8], bytes_per_sample: i32) -> Self {
        verify_bytes_per_sample(bytes_per_sample);
        Self::from_span(data, bytes_per_sample)
    }

    /// `AudioChunk(base::span<const uint8_t> data_span, int bytes_per_sample)`:
    /// creates a chunk with a copy of `data_span`. Unlike [`Self::from_bytes`],
    /// this does not check the value of `bytes_per_sample` itself, as in C++.
    ///
    /// # Panics
    ///
    /// Panics if the length of `data_span` is not a multiple of
    /// `bytes_per_sample`, or if `bytes_per_sample` is not positive.
    pub fn from_span(data_span: &[u8], bytes_per_sample: i32) -> Self {
        assert_eq!(
            data_span.len() % bytes_per_sample_usize(bytes_per_sample),
            0
        );
        Self {
            data: data_span.to_vec(),
            bytes_per_sample,
        }
    }

    /// `IsEmpty`: true if the chunk has no bytes.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// `bytes_per_sample()`.
    pub fn bytes_per_sample(&self) -> i32 {
        self.bytes_per_sample
    }

    /// `AsStringView`: the bytes of the chunk. The bytes are not required to
    /// be UTF-8.
    pub fn as_string_view(&self) -> &[u8] {
        &self.data
    }

    /// `AsString`: a copy of the bytes of the chunk.
    pub fn as_string(&self) -> Vec<u8> {
        self.data.clone()
    }

    /// `NumSamples`: the number of samples, that is the number of bytes
    /// divided by `bytes_per_sample`.
    pub fn num_samples(&self) -> usize {
        self.data.len() / bytes_per_sample_usize(self.bytes_per_sample)
    }

    /// `GetSample16`: the sample at `index`, or `None` if `index` is out of
    /// range.
    ///
    /// # Panics
    ///
    /// Panics if `bytes_per_sample` is not 2, as the C++ `CHECK` does in
    /// `SamplesData16AsSpan`.
    pub fn get_sample16(&self, index: usize) -> Option<i16> {
        assert_eq!(self.bytes_per_sample, 2);
        let start = index.checked_mul(2)?;
        match self.data.get(start..start.checked_add(2)?)? {
            [a, b] => Some(i16::from_ne_bytes([*a, *b])),
            _ => None,
        }
    }

    /// `SamplesData16AsSpan`: a copy of the samples, in native byte order.
    ///
    /// # Panics
    ///
    /// Panics if `bytes_per_sample` is not 2.
    pub fn samples_data16_as_span(&self) -> Vec<i16> {
        assert_eq!(self.bytes_per_sample, 2);
        self.data
            .chunks_exact(2)
            .map(|pair| match pair {
                [a, b] => i16::from_ne_bytes([*a, *b]),
                _ => 0,
            })
            .collect()
    }

    /// `SamplesData16AsWriteableSpan`: the samples, which can be written.
    ///
    /// # Panics
    ///
    /// Panics if `bytes_per_sample` is not 2.
    pub fn samples_data16_as_writeable_span(&mut self) -> Samples16Mut<'_> {
        assert_eq!(self.bytes_per_sample, 2);
        Samples16Mut {
            bytes: &mut self.data,
        }
    }

    /// `data()`: the bytes of the chunk, aligned to `bytes_per_sample`.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// `writable_data()`: the bytes of the chunk, which can be written.
    pub fn writable_data(&mut self) -> &mut [u8] {
        &mut self.data
    }
}

/// Converts `bytes_per_sample` for division and length checks.
///
/// # Panics
///
/// Panics if `bytes_per_sample` is not positive, which C++ would divide by.
fn bytes_per_sample_usize(bytes_per_sample: i32) -> usize {
    match usize::try_from(bytes_per_sample) {
        Ok(value) if value > 0 => value,
        _ => panic!("bytes_per_sample must be positive"),
    }
}

/// `AudioBuffer`: a FIFO of chunks, which are copied when enqueued.
#[derive(Debug)]
pub struct AudioBuffer {
    chunks: VecDeque<Arc<AudioChunk>>,
    bytes_per_sample: i32,
}

impl AudioBuffer {
    /// Creates an empty buffer.
    ///
    /// # Panics
    ///
    /// Panics if `bytes_per_sample` is not 1, 2 or 4.
    pub fn new(bytes_per_sample: i32) -> Self {
        verify_bytes_per_sample(bytes_per_sample);
        Self {
            chunks: VecDeque::new(),
            bytes_per_sample,
        }
    }

    /// `Enqueue`: enqueues a copy of `data` as one chunk.
    ///
    /// # Panics
    ///
    /// Panics if the length of `data` is not a multiple of `bytes_per_sample`.
    pub fn enqueue(&mut self, data: &[u8]) {
        self.chunks.push_back(Arc::new(AudioChunk::from_bytes(
            data,
            self.bytes_per_sample,
        )));
    }

    /// `DequeueSingleChunk`: removes the oldest chunk, without merging it with
    /// the others. Returns `None` if the buffer is empty. Debug builds assert
    /// that the buffer is not empty, as the C++ `DCHECK` does.
    pub fn dequeue_single_chunk(&mut self) -> Option<Arc<AudioChunk>> {
        debug_assert!(!self.chunks.is_empty());
        self.chunks.pop_front()
    }

    /// `DequeueAll`: removes all chunks, and returns them merged in one chunk.
    /// Returns an empty chunk if the buffer is empty.
    ///
    /// # Panics
    ///
    /// Panics if the total size of the chunks overflows `usize`.
    pub fn dequeue_all(&mut self) -> Arc<AudioChunk> {
        if self.chunks.is_empty() {
            return Arc::new(AudioChunk::new(self.bytes_per_sample));
        }
        let Some(total_size) = self
            .chunks
            .iter()
            .try_fold(0usize, |total, chunk| total.checked_add(chunk.data().len()))
        else {
            panic!("the total size of the chunks overflows");
        };
        let mut merged = AudioChunk::with_length(total_size, self.bytes_per_sample);
        let mut remaining = merged.writable_data();
        for chunk in &self.chunks {
            let (dest, rest) = remaining.split_at_mut(chunk.data().len());
            dest.copy_from_slice(chunk.data());
            remaining = rest;
        }
        assert!(remaining.is_empty());
        self.clear();
        Arc::new(merged)
    }

    /// `Clear`: removes and frees all the enqueued chunks.
    pub fn clear(&mut self) {
        self.chunks.clear();
    }

    /// `IsEmpty`: true if no chunk is enqueued.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors() {
        let bytes_per_sample = 2;
        let length: usize = 10;

        // Empty constructor.
        let chunk1 = AudioChunk::new(bytes_per_sample);
        assert!(chunk1.is_empty());
        assert_eq!(chunk1.bytes_per_sample(), bytes_per_sample);
        assert_eq!(chunk1.data().len(), 0);

        // Length constructor.
        let chunk2 = AudioChunk::with_length(length, bytes_per_sample);
        assert!(!chunk2.is_empty());
        assert_eq!(chunk2.data().len(), length);
        for &byte in chunk2.data() {
            assert_eq!(byte, 0);
        }

        // Data constructor.
        let data: [u8; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        let chunk3 = AudioChunk::from_bytes(&data, bytes_per_sample);
        assert_eq!(chunk3.data().len(), data.len());
        assert_eq!(chunk3.data(), &data[..]);

        // Span constructor.
        let data_span: &[u8] = &data;
        let chunk4 = AudioChunk::from_span(data_span, bytes_per_sample);
        assert_eq!(chunk4.data().len(), data_span.len());
        assert_eq!(chunk4.data(), data_span);
    }

    #[test]
    fn empty_length() {
        let bytes_per_sample = 1;

        // Length constructor.
        let chunk = AudioChunk::with_length(0, bytes_per_sample);
        assert!(chunk.is_empty());

        // Data constructor.
        let data: [u8; 0] = [];
        let chunk2 = AudioChunk::from_bytes(&data, bytes_per_sample);
        assert!(chunk2.is_empty());

        // Span constructor.
        let data_span: &[u8] = &data;
        let chunk3 = AudioChunk::from_span(data_span, bytes_per_sample);
        assert!(chunk3.is_empty());
    }

    #[test]
    fn as_string_view() {
        let chunk = AudioChunk::from_bytes(b"Hello", 1);
        assert_eq!(chunk.as_string_view(), b"Hello");
        assert_eq!(chunk.as_string(), b"Hello".to_vec());
    }

    #[test]
    fn as_string_view_keeps_bytes_that_are_not_utf8() {
        let chunk = AudioChunk::from_bytes(&[0xff, 0x00, 0xfe], 1);
        assert_eq!(chunk.as_string_view(), &[0xff, 0x00, 0xfe][..]);
        assert_eq!(chunk.as_string(), vec![0xff, 0x00, 0xfe]);
    }

    #[test]
    fn writable_data() {
        let bytes_per_sample = 1;
        let length: usize = 5;
        let mut chunk = AudioChunk::with_length(length, bytes_per_sample);
        {
            let writable = chunk.writable_data();
            assert_eq!(writable.len(), length);
            for (i, byte) in writable.iter_mut().enumerate() {
                *byte = u8::try_from(i + 1).unwrap_or(0);
            }
        }
        for i in 0..length {
            assert_eq!(chunk.data().get(i).copied(), u8::try_from(i + 1).ok());
        }
    }

    #[test]
    fn num_samples() {
        let bytes_per_sample = 2;
        let length: usize = 10;
        let chunk = AudioChunk::with_length(length, bytes_per_sample);
        assert_eq!(chunk.num_samples(), length / 2);
    }

    #[test]
    fn get_sample16() {
        let bytes_per_sample = 2;
        let samples: [i16; 3] = [0x0102, 0x0304, 0x0506];
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_ne_bytes()).collect();
        let chunk = AudioChunk::from_bytes(&data, bytes_per_sample);
        assert_eq!(chunk.num_samples(), 3);
        assert_eq!(chunk.get_sample16(0), Some(samples[0]));
        assert_eq!(chunk.get_sample16(1), Some(samples[1]));
        assert_eq!(chunk.get_sample16(2), Some(samples[2]));
        assert_eq!(chunk.get_sample16(3), None);

        let span = chunk.samples_data16_as_span();
        assert_eq!(span.len(), 3);
        assert_eq!(span.first().copied(), Some(samples[0]));
        assert_eq!(span.get(1).copied(), Some(samples[1]));
        assert_eq!(span.get(2).copied(), Some(samples[2]));
    }

    #[test]
    fn samples_data16_writeable_span_writes_bytes() {
        let mut chunk = AudioChunk::with_length(4, 2);
        {
            let mut samples = chunk.samples_data16_as_writeable_span();
            assert_eq!(samples.len(), 2);
            assert!(samples.set(0, -2));
            assert!(samples.set(1, 300));
            assert!(!samples.set(2, 1));
            assert_eq!(samples.get(0), Some(-2));
            assert_eq!(samples.get(1), Some(300));
            assert_eq!(samples.get(2), None);
        }
        assert_eq!(chunk.get_sample16(0), Some(-2));
        assert_eq!(chunk.get_sample16(1), Some(300));
    }

    #[test]
    fn audio_buffer_basic() {
        let bytes_per_sample = 2;
        let mut buffer = AudioBuffer::new(bytes_per_sample);
        assert!(buffer.is_empty());

        let data1: [u8; 4] = [1, 2, 3, 4];
        buffer.enqueue(&data1);
        assert!(!buffer.is_empty());

        let data2: [u8; 6] = [5, 6, 7, 8, 9, 10];
        buffer.enqueue(&data2);

        // dequeue_single_chunk
        let chunk1 = buffer.dequeue_single_chunk();
        let Some(chunk1) = chunk1 else {
            panic!("the buffer has two chunks");
        };
        assert_eq!(chunk1.data().len(), data1.len());
        assert_eq!(chunk1.data(), &data1[..]);
        assert!(!buffer.is_empty());

        let chunk2 = buffer.dequeue_single_chunk();
        let Some(chunk2) = chunk2 else {
            panic!("the buffer has a second chunk");
        };
        assert_eq!(chunk2.data().len(), data2.len());
        assert_eq!(chunk2.data(), &data2[..]);
        assert!(buffer.is_empty());
    }

    #[test]
    fn audio_buffer_dequeue_all() {
        let bytes_per_sample = 2;
        let mut buffer = AudioBuffer::new(bytes_per_sample);
        let data1: [u8; 4] = [1, 2, 3, 4];
        let data2: [u8; 6] = [5, 6, 7, 8, 9, 10];
        buffer.enqueue(&data1);
        buffer.enqueue(&data2);

        let merged = buffer.dequeue_all();
        assert!(buffer.is_empty());
        assert_eq!(merged.data().len(), data1.len() + data2.len());
        let expected: [u8; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        assert_eq!(merged.data(), &expected[..]);
    }

    #[test]
    fn audio_buffer_clear() {
        let bytes_per_sample = 2;
        let mut buffer = AudioBuffer::new(bytes_per_sample);
        let data: [u8; 4] = [1, 2, 3, 4];
        buffer.enqueue(&data);
        assert!(!buffer.is_empty());
        buffer.clear();
        assert!(buffer.is_empty());
    }

    #[test]
    fn audio_buffer_dequeue_empty() {
        let bytes_per_sample = 2;
        let mut buffer = AudioBuffer::new(bytes_per_sample);
        assert!(buffer.is_empty());

        // dequeue_all returns an empty chunk.
        let merged = buffer.dequeue_all();
        assert!(merged.is_empty());
        assert_eq!(merged.data().len(), 0);
        assert_eq!(merged.bytes_per_sample(), bytes_per_sample);
    }

    #[test]
    #[should_panic]
    fn invalid_bytes_per_sample_panics() {
        let _ = AudioBuffer::new(3);
    }
}
