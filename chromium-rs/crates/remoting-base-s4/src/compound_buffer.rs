// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/compound_buffer.h` and `remoting/base/compound_buffer.cc`.
//!
//! A [`CompoundBuffer`] is a sequence of pieces, each a view into a shared
//! buffer. The C++ pieces are `scoped_refptr<net::IOBuffer>` with a span. Here
//! a piece is an `Rc<dyn IOBuffer>` with a start and a length into its span.
//!
//! A span that is passed in and that is not inside the buffer cannot be kept
//! in safe Rust, so such a span is copied into a [`WrappedIOBuffer`]. The C++
//! code only has a weak DCHECK for this, and the bytes that are read are the
//! same.
//!
//! The C++ `ZeroCopyInputStream` of protobuf is not in any crate of this
//! workspace. The part of its interface that the stream uses is the trait
//! [`ZeroCopyInputStream`] below.

use std::collections::VecDeque;
use std::rc::Rc;

use net_base_s4::io_buffer::{IOBuffer, IOBufferWithSize, WrappedIOBuffer};

/// The part of `google::protobuf::io::ZeroCopyInputStream` that the
/// [`CompoundBufferInputStream`] implements.
///
/// The C++ `Next(const void** data, int* size)` returns `false` at the end of
/// the stream. Here `next` returns the bytes of the chunk, or `None`.
pub trait ZeroCopyInputStream {
    /// Returns the next chunk of the stream, or `None` at the end.
    fn next(&mut self) -> Option<&[u8]>;

    /// Backs up `count` bytes of the chunk that `next` returned last.
    fn back_up(&mut self, count: i32);

    /// Skips `count` bytes. Returns `false` if the stream ends first.
    fn skip(&mut self, count: i32) -> bool;

    /// The number of bytes that have been read from the stream.
    fn byte_count(&self) -> i64;
}

/// One piece of a [`CompoundBuffer`]. `DataChunk` in C++.
#[derive(Clone)]
struct DataChunk {
    buffer: Rc<dyn IOBuffer>,
    // The piece is `buffer.span()[start..start + len]`.
    start: usize,
    len: usize,
}

impl DataChunk {
    /// The bytes of the piece.
    fn data(&self) -> &[u8] {
        let span = self.buffer.span();
        span.get(self.start..self.start.saturating_add(self.len))
            .unwrap_or(&[])
    }
}

/// Returns the offset of `inner` within `outer`, if `inner` is a sub-span of
/// `outer`. Only the addresses are compared; no memory is read.
fn offset_within(outer: &[u8], inner: &[u8]) -> Option<usize> {
    let start = (inner.as_ptr() as usize).checked_sub(outer.as_ptr() as usize)?;
    let end = start.checked_add(inner.len())?;
    (end <= outer.len()).then_some(start)
}

/// Creates a piece for `data`, which is a view into `buffer`. A span that is not
/// in `buffer` is copied.
fn new_chunk(buffer: Rc<dyn IOBuffer>, data: &[u8]) -> DataChunk {
    match offset_within(buffer.span(), data) {
        Some(start) => DataChunk {
            buffer,
            start,
            len: data.len(),
        },
        None => DataChunk {
            buffer: Rc::new(WrappedIOBuffer::new(data)),
            start: 0,
            len: data.len(),
        },
    }
}

/// Creates a piece with the first `size` bytes of `buffer`.
///
/// # Panics
///
/// Panics if `size` is larger than the buffer. C++ `span::first` checks this.
fn whole_prefix_chunk(buffer: Rc<dyn IOBuffer>, size: usize) -> DataChunk {
    let len = buffer.span().len();
    assert!(
        size <= len,
        "CompoundBuffer: size {size} is past the buffer"
    );
    let data = buffer.first(size);
    new_chunk(buffer.clone(), data)
}

/// A buffer that is made of several pieces. The pieces are not copied when
/// they are added.
#[derive(Default)]
pub struct CompoundBuffer {
    chunks: VecDeque<DataChunk>,
    total_bytes: usize,
    locked: bool,
}

impl CompoundBuffer {
    /// Creates an empty buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Removes all data.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is locked (`CHECK` in C++).
    pub fn clear(&mut self) {
        assert!(!self.locked, "CompoundBuffer::clear on a locked buffer");
        self.chunks.clear();
        self.total_bytes = 0;
    }

    /// Adds the first `size` bytes of `buffer` to the end.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is locked, or if `size` is larger than `buffer`
    /// (`span::first` in C++).
    pub fn append(&mut self, buffer: Rc<dyn IOBuffer>, size: usize) {
        let chunk = whole_prefix_chunk(buffer, size);
        self.append_chunk(chunk);
    }

    /// Adds `data` to the end. `data` is a view into `buffer`.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is locked.
    pub fn append_span(&mut self, buffer: Rc<dyn IOBuffer>, data: &[u8]) {
        debug_assert!(!data.is_empty());
        let chunk = new_chunk(buffer, data);
        self.append_chunk(chunk);
    }

    /// Adds the pieces of `buffer` to the end, in order.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is locked.
    pub fn append_buffer(&mut self, buffer: &CompoundBuffer) {
        for chunk in &buffer.chunks {
            self.append_span(chunk.buffer.clone(), chunk.data());
        }
    }

    /// Adds the first `size` bytes of `buffer` to the front.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is locked, or if `size` is larger than `buffer`
    /// (`span::first` in C++).
    pub fn prepend(&mut self, buffer: Rc<dyn IOBuffer>, size: usize) {
        let chunk = whole_prefix_chunk(buffer, size);
        self.prepend_chunk(chunk);
    }

    /// Adds `data` to the front. `data` is a view into `buffer`.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is locked.
    pub fn prepend_span(&mut self, buffer: Rc<dyn IOBuffer>, data: &[u8]) {
        debug_assert!(!data.is_empty());
        let chunk = new_chunk(buffer, data);
        self.prepend_chunk(chunk);
    }

    /// Adds the pieces of `buffer` to the front. As in C++, each piece is put
    /// in front of the previous one, so the pieces end up in reverse order.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is locked.
    pub fn prepend_buffer(&mut self, buffer: &CompoundBuffer) {
        for chunk in &buffer.chunks {
            self.prepend_span(chunk.buffer.clone(), chunk.data());
        }
    }

    /// Copies `data` into a new buffer and adds it to the end.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is locked.
    pub fn append_copy_of(&mut self, data: &[u8]) {
        let size = data.len();
        let mut buffer = IOBufferWithSize::new(size);
        copy_into(buffer.span_mut(), data);
        self.append(Rc::new(buffer), size);
    }

    /// Copies `data` into a new buffer and adds it to the front.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is locked.
    pub fn prepend_copy_of(&mut self, data: &[u8]) {
        let size = data.len();
        let mut buffer = IOBufferWithSize::new(size);
        copy_into(buffer.span_mut(), data);
        self.prepend(Rc::new(buffer), size);
    }

    /// Drops `bytes` bytes from the beginning.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is locked.
    pub fn crop_front(&mut self, mut bytes: usize) {
        assert!(
            !self.locked,
            "CompoundBuffer::crop_front on a locked buffer"
        );
        if self.total_bytes <= bytes {
            self.clear();
            return;
        }
        self.total_bytes -= bytes;
        while let Some(len) = self
            .chunks
            .front()
            .map(|chunk| chunk.len)
            .filter(|&len| len <= bytes)
        {
            bytes -= len;
            self.chunks.pop_front();
        }
        if bytes > 0 {
            if let Some(front) = self.chunks.front_mut() {
                front.start += bytes;
                front.len -= bytes;
                bytes = 0;
            }
        }
        debug_assert_eq!(bytes, 0);
    }

    /// Drops `bytes` bytes from the end.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is locked.
    pub fn crop_back(&mut self, mut bytes: usize) {
        assert!(!self.locked, "CompoundBuffer::crop_back on a locked buffer");
        if self.total_bytes <= bytes {
            self.clear();
            return;
        }
        self.total_bytes -= bytes;
        while let Some(len) = self
            .chunks
            .back()
            .map(|chunk| chunk.len)
            .filter(|&len| len <= bytes)
        {
            bytes -= len;
            self.chunks.pop_back();
        }
        if bytes > 0 {
            if let Some(back) = self.chunks.back_mut() {
                back.len -= bytes;
                bytes = 0;
            }
        }
        debug_assert_eq!(bytes, 0);
    }

    /// The current size of the buffer.
    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Locks the buffer. After this, no data can be added or removed. The
    /// content can still change if other objects hold the IOBuffers.
    pub fn lock(&mut self) {
        self.locked = true;
    }

    /// Whether the buffer is locked.
    pub fn locked(&self) -> bool {
        self.locked
    }

    /// Creates an `IOBufferWithSize` with a copy of all the data.
    pub fn to_io_buffer_with_size(&self) -> Rc<IOBufferWithSize> {
        let mut result = IOBufferWithSize::new(self.total_bytes);
        self.copy_to(result.span_mut());
        Rc::new(result)
    }

    /// Copies all the data into `data`, up to its length.
    pub fn copy_to(&self, data: &mut [u8]) {
        let mut rest = data;
        for chunk in &self.chunks {
            if rest.is_empty() {
                break;
            }
            let bytes_to_copy = rest.len().min(chunk.len);
            let Some((head, tail)) = rest.split_at_mut_checked(bytes_to_copy) else {
                break;
            };
            copy_into(head, chunk.data());
            rest = tail;
        }
    }

    /// Clears the buffer and sets it to the bytes from `start` up to `end` of
    /// `source`. The data is not copied.
    pub fn copy_from(&mut self, source: &CompoundBuffer, start: usize, end: usize) {
        // Check that `start` <= `end` <= `total_bytes`.
        debug_assert!(start <= end);
        debug_assert!(end <= source.total_bytes());
        self.clear();
        if end == start {
            return;
        }
        // Add the pieces of `source` that are in the interval.
        let mut pos = 0;
        for chunk in &source.chunks {
            // Add data from the current piece only if it is in the interval.
            if pos + chunk.len > start && pos < end {
                let relative_start = start.saturating_sub(pos);
                let relative_end = chunk.len.min(end - pos);
                debug_assert!(relative_start < relative_end);
                let data = chunk
                    .data()
                    .get(relative_start..relative_end)
                    .unwrap_or(&[]);
                self.append_span(chunk.buffer.clone(), data);
            }
            pos += chunk.len;
            if pos >= end {
                // All the data needed has been added.
                break;
            }
        }
        debug_assert_eq!(self.total_bytes, end - start);
    }

    fn append_chunk(&mut self, chunk: DataChunk) {
        assert!(!self.locked, "CompoundBuffer::append on a locked buffer");
        self.total_bytes += chunk.len;
        self.chunks.push_back(chunk);
    }

    fn prepend_chunk(&mut self, chunk: DataChunk) {
        assert!(!self.locked, "CompoundBuffer::prepend on a locked buffer");
        self.total_bytes += chunk.len;
        self.chunks.push_front(chunk);
    }
}

/// Copies `src` into the start of `dst`. Only the bytes that fit are copied.
fn copy_into(dst: &mut [u8], src: &[u8]) {
    for (d, s) in dst.iter_mut().zip(src) {
        *d = *s;
    }
}

/// A [`ZeroCopyInputStream`] over a locked [`CompoundBuffer`]. It returns each
/// piece of the buffer in turn.
pub struct CompoundBufferInputStream<'a> {
    buffer: &'a CompoundBuffer,
    current_chunk: usize,
    current_chunk_position: usize,
    position: usize,
    last_returned_size: usize,
}

impl<'a> CompoundBufferInputStream<'a> {
    /// Creates a stream over `buffer`, which must be locked.
    pub fn new(buffer: &'a CompoundBuffer) -> Self {
        debug_assert!(buffer.locked());
        Self {
            buffer,
            current_chunk: 0,
            current_chunk_position: 0,
            position: 0,
            last_returned_size: 0,
        }
    }

    /// The number of bytes that have been read from the stream.
    pub fn position(&self) -> usize {
        self.position
    }
}

impl ZeroCopyInputStream for CompoundBufferInputStream<'_> {
    fn next(&mut self) -> Option<&[u8]> {
        let buffer: &CompoundBuffer = self.buffer;
        if let Some(chunk) = buffer.chunks.get(self.current_chunk) {
            // Reply with the bytes remaining in the current piece.
            let data = chunk.data();
            let read_size = data.len().saturating_sub(self.current_chunk_position);
            let slice = data.get(self.current_chunk_position..).unwrap_or(&[]);

            // Adjust the position.
            self.current_chunk += 1;
            self.current_chunk_position = 0;
            self.position += read_size;
            self.last_returned_size = read_size;
            return Some(slice);
        }

        debug_assert_eq!(self.position, buffer.total_bytes());
        // At the end of the stream, `last_returned_size` is reset to zero, so
        // that no backup is possible. This is the same as protobuf's
        // ArrayInputStream.
        self.last_returned_size = 0;
        None
    }

    fn back_up(&mut self, count: i32) {
        debug_assert!(count >= 0, "BackUp with a negative count");
        let count = usize::try_from(count).unwrap_or(0);
        debug_assert!(count <= self.last_returned_size);
        debug_assert!(self.current_chunk > 0);

        // Go back one piece, and back up the offset by `count` bytes.
        self.current_chunk = self.current_chunk.saturating_sub(1);
        let chunk_len = self
            .buffer
            .chunks
            .get(self.current_chunk)
            .map_or(0, |chunk| chunk.len);
        self.current_chunk_position = chunk_len.saturating_sub(count);
        self.position = self.position.saturating_sub(count);

        // Prevent additional backups.
        self.last_returned_size = 0;
    }

    fn skip(&mut self, count: i32) -> bool {
        debug_assert!(count >= 0);
        self.last_returned_size = 0;
        let mut count = count;
        while count > 0 && self.current_chunk < self.buffer.chunks.len() {
            let Some(chunk) = self.buffer.chunks.get(self.current_chunk) else {
                break;
            };
            let remaining = chunk.len.saturating_sub(self.current_chunk_position);
            let read = remaining.min(usize::try_from(count).unwrap_or(0));

            // Advance the offset and the position in the current piece.
            self.current_chunk_position += read;
            self.position += read;
            count -= i32::try_from(read).unwrap_or(0);

            // When the current piece is read to the end, go to the next one.
            if self.current_chunk_position == chunk.len {
                self.current_chunk += 1;
                self.current_chunk_position = 0;
            }
        }
        count == 0
    }

    fn byte_count(&self) -> i64 {
        i64::try_from(self.position).unwrap_or(i64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA_SIZE: usize = 1024;

    // Chunk sizes used to append and prepend data to the buffer.
    const CHUNK_SIZES0: &[i32] = &[DATA_SIZE as i32, -1];
    const CHUNK_SIZES1: &[i32] = &[1, 10, 20, -1];

    // Chunk sizes used to test CopyFrom().
    const COPY_SIZES0: &[i32] = &[10, 3, -1];
    const COPY_SIZES1: &[i32] = &[20, -1];

    const CROP_SIZES: &[i32] = &[1, -1];

    /// Iterates over the pieces of `[0, DATA_SIZE)` with the sizes in `sizes`,
    /// which repeat after the -1 at the end. `f` is called with each position
    /// and size.
    fn iterate_over_pieces(sizes: &[i32], mut f: impl FnMut(usize, usize)) {
        assert!(sizes.first().is_some_and(|&size| size > 0));
        let mut pos = 0;
        let mut index = 0;
        while pos < DATA_SIZE {
            let size = usize::try_from(sizes[index])
                .unwrap_or(0)
                .min(DATA_SIZE - pos);
            index += 1;
            if sizes.get(index).is_none_or(|&next| next <= 0) {
                index = 0;
            }
            f(pos, size);
            pos += size;
        }
    }

    struct Fixture {
        target: CompoundBuffer,
        data: Rc<IOBufferWithSize>,
    }

    impl Fixture {
        fn new() -> Self {
            let mut data = IOBufferWithSize::new(DATA_SIZE);
            for (i, byte) in data.span_mut().iter_mut().enumerate() {
                // The C++ stores `i` as a uint8_t.
                *byte = i as u8;
            }
            Self {
                target: CompoundBuffer::new(),
                data: Rc::new(data),
            }
        }

        fn append(&mut self, pos: usize, size: usize) {
            let data = self.data.clone();
            self.target
                .append_span(data.clone(), &data.span()[pos..pos + size]);
        }

        fn append_copy_of(&mut self, pos: usize, size: usize) {
            let data = self.data.clone();
            self.target.append_copy_of(&data.span()[pos..pos + size]);
        }

        fn prepend(&mut self, pos: usize, size: usize) {
            let data = self.data.clone();
            let start = DATA_SIZE - pos - size;
            self.target
                .prepend_span(data.clone(), &data.span()[start..start + size]);
        }

        fn prepend_copy_of(&mut self, pos: usize, size: usize) {
            let data = self.data.clone();
            let start = DATA_SIZE - pos - size;
            self.target
                .prepend_copy_of(&data.span()[start..start + size]);
        }

        fn test_copy_from(&self, pos: usize, size: usize) {
            let mut copy = CompoundBuffer::new();
            copy.copy_from(&self.target, pos, pos + size);
            assert!(compare_data(&copy, &self.data.span()[pos..pos + size]));
        }

        fn test_crop_front(&self, pos: usize) {
            let mut cropped = CompoundBuffer::new();
            cropped.copy_from(&self.target, 0, self.target.total_bytes());
            cropped.crop_front(pos);
            assert!(compare_data(
                &cropped,
                &self.data.span()[pos..self.target.total_bytes()]
            ));
        }

        fn test_crop_back(&self, pos: usize) {
            let mut cropped = CompoundBuffer::new();
            cropped.copy_from(&self.target, 0, self.target.total_bytes());
            cropped.crop_back(pos);
            assert!(compare_data(
                &cropped,
                &self.data.span()[..self.target.total_bytes() - pos]
            ));
        }
    }

    /// Whether `buffer` holds exactly `expected`.
    fn compare_data(buffer: &CompoundBuffer, expected: &[u8]) -> bool {
        let data = buffer.to_io_buffer_with_size();
        buffer.total_bytes() == expected.len() && data.span() == expected
    }

    /// Reads up to `size` bytes from `input`, as the C++ `ReadFromInput` does.
    fn read_from_input(input: &mut CompoundBufferInputStream<'_>, size: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(size);
        let mut out_size = size;
        loop {
            let Some(in_bytes) = input.next() else {
                return out;
            };
            let in_size = in_bytes.len();
            if out_size <= in_size {
                out.extend_from_slice(&in_bytes[..out_size]);
                if in_size > out_size {
                    input.back_up(i32::try_from(in_size - out_size).unwrap_or(i32::MAX));
                }
                return out;
            }
            out.extend_from_slice(in_bytes);
            out_size -= in_size;
        }
    }

    /// Reads `expected` from `input` and checks the bytes, as C++ `ReadString`.
    fn read_string(input: &mut CompoundBufferInputStream<'_>, expected: &str) {
        let read = read_from_input(input, expected.len());
        assert_eq!(read.len(), expected.len(), "{expected}");
        assert_eq!(read, expected.as_bytes(), "{expected}");
    }

    /// Builds the buffer that the C++ `PrepareData` builds. The data is split
    /// into pieces of one and two bytes, and the NUL of the literal is included
    /// in the last piece, as in C++.
    fn prepare_data() -> CompoundBuffer {
        const TEST_DATA: &[u8] =
            b"Hello world!This is testingMultipleArrayInputStreamfor Chromoting\0";
        // The C++ literal has 65 characters, and splits them in this count.
        let length = 65;
        let mut segments = (length / 3) * 2;
        let remaining_chars = length % 3;
        if remaining_chars != 0 {
            if remaining_chars == 1 {
                segments += 1;
            } else {
                segments += 2;
            }
        }

        let mut result = CompoundBuffer::new();
        let mut offset = 0;
        for i in 0..segments {
            let size = if i % 2 == 0 { 1 } else { 2 };
            let piece = TEST_DATA.get(offset..offset + size).unwrap_or(&[]);
            result.append(Rc::new(WrappedIOBuffer::new(piece)), size);
            offset += size;
        }
        result.lock();
        result
    }

    #[test]
    fn append() {
        let mut f = Fixture::new();
        f.target.clear();
        iterate_over_pieces(CHUNK_SIZES0, |pos, size| f.append(pos, size));
        assert!(compare_data(&f.target, &f.data.span()[..DATA_SIZE]));

        f.target.clear();
        iterate_over_pieces(CHUNK_SIZES1, |pos, size| f.append(pos, size));
        assert!(compare_data(&f.target, &f.data.span()[..DATA_SIZE]));
    }

    #[test]
    fn append_copy_of() {
        let mut f = Fixture::new();
        f.target.clear();
        iterate_over_pieces(CHUNK_SIZES0, |pos, size| f.append_copy_of(pos, size));
        assert!(compare_data(&f.target, &f.data.span()[..DATA_SIZE]));

        f.target.clear();
        iterate_over_pieces(CHUNK_SIZES1, |pos, size| f.append_copy_of(pos, size));
        assert!(compare_data(&f.target, &f.data.span()[..DATA_SIZE]));
    }

    #[test]
    fn prepend() {
        let mut f = Fixture::new();
        f.target.clear();
        iterate_over_pieces(CHUNK_SIZES0, |pos, size| f.prepend(pos, size));
        assert!(compare_data(&f.target, &f.data.span()[..DATA_SIZE]));

        f.target.clear();
        iterate_over_pieces(CHUNK_SIZES1, |pos, size| f.prepend(pos, size));
        assert!(compare_data(&f.target, &f.data.span()[..DATA_SIZE]));
    }

    #[test]
    fn prepend_copy_of() {
        let mut f = Fixture::new();
        f.target.clear();
        iterate_over_pieces(CHUNK_SIZES0, |pos, size| f.prepend_copy_of(pos, size));
        assert!(compare_data(&f.target, &f.data.span()[..DATA_SIZE]));

        f.target.clear();
        iterate_over_pieces(CHUNK_SIZES1, |pos, size| f.prepend_copy_of(pos, size));
        assert!(compare_data(&f.target, &f.data.span()[..DATA_SIZE]));
    }

    #[test]
    fn crop_front() {
        let mut f = Fixture::new();
        f.target.clear();
        iterate_over_pieces(CHUNK_SIZES1, |pos, size| f.append(pos, size));
        iterate_over_pieces(CROP_SIZES, |pos, _| f.test_crop_front(pos));
    }

    #[test]
    fn crop_back() {
        let mut f = Fixture::new();
        f.target.clear();
        iterate_over_pieces(CHUNK_SIZES1, |pos, size| f.append(pos, size));
        iterate_over_pieces(CROP_SIZES, |pos, _| f.test_crop_back(pos));
    }

    #[test]
    fn copy_from() {
        let mut f = Fixture::new();
        f.target.clear();
        iterate_over_pieces(CHUNK_SIZES1, |pos, size| f.append(pos, size));
        iterate_over_pieces(COPY_SIZES0, |pos, size| f.test_copy_from(pos, size));
        iterate_over_pieces(COPY_SIZES1, |pos, size| f.test_copy_from(pos, size));
    }

    #[test]
    #[should_panic(expected = "past the buffer")]
    fn append_past_the_end_of_the_buffer_panics() {
        // C++ `span::first` checks that the count fits, so this is a CHECK.
        let mut buffer = CompoundBuffer::new();
        buffer.append(Rc::new(WrappedIOBuffer::new(b"abc")), 4);
    }

    #[test]
    fn input_stream() {
        let buffer = prepare_data();
        let mut stream = CompoundBufferInputStream::new(&buffer);
        read_string(&mut stream, "Hello world!");
        read_string(&mut stream, "This ");
        read_string(&mut stream, "is test");
        assert!(stream.skip(3));
        read_string(&mut stream, "MultipleArrayInput");
        assert!(stream.skip(6));
        read_string(&mut stream, "f");
        read_string(&mut stream, "o");
        read_string(&mut stream, "r");
        read_string(&mut stream, " ");
        read_string(&mut stream, "Chromoting");
    }
}
