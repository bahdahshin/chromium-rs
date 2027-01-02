// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webrtc_logging/common/partial_circular_buffer.h` and
//! `.cc`.
//!
//! A circular buffer over a byte slice. The slice starts with a header of three
//! `u32` values in native byte order, then the data: `total_written`,
//! `wrap_position` and `end_position`, as the C++ `BufferData` struct has them.
//! The data is the rest of the slice.
//!
//! The C++ code reads the header through a pointer cast, and checks its values
//! only with `DCHECK`. Here the header is read and written with byte copies.
//! The arithmetic saturates where the C++ arithmetic would wrap, and a write
//! stops instead of looping when the header is inconsistent. For a header that
//! the C++ code accepts, the results are the same.

/// The size of the header: three `u32` values, as `offsetof(BufferData, data)`.
const HEADER_SIZE: usize = 12;
const TOTAL_WRITTEN_OFFSET: usize = 0;
const WRAP_POSITION_OFFSET: usize = 4;
const END_POSITION_OFFSET: usize = 8;

/// A circular buffer whose state is in the buffer itself, so that a second
/// object over the same buffer reads and writes the same data.
pub struct PartialCircularBuffer<'a> {
    buffer: &'a mut [u8],
    position: usize,
    total_read: usize,
}

/// Copies as much of `src` as fits in `dst`, and returns the number of bytes.
fn copy_prefix(dst: &mut [u8], src: &[u8]) -> usize {
    let count = dst.len().min(src.len());
    if let (Some(dst), Some(src)) = (dst.get_mut(..count), src.get(..count)) {
        dst.copy_from_slice(src);
    }
    count
}

impl<'a> PartialCircularBuffer<'a> {
    /// Opens a buffer that was written before. The header is read as it is.
    pub fn new(buffer: &'a mut [u8]) -> Self {
        Self {
            buffer,
            position: 0,
            total_read: 0,
        }
    }

    /// Opens a buffer for writing. If `append` is false, the buffer is cleared
    /// and the data wraps at `wrap_position`. If it is true, writing continues
    /// at the end of the data that is there.
    pub fn with_wrap(buffer: &'a mut [u8], wrap_position: u32, append: bool) -> Self {
        let mut pcb = Self {
            buffer,
            position: 0,
            total_read: 0,
        };
        if append {
            pcb.position = pcb.end_position();
        } else {
            pcb.set_total_written(0);
            pcb.set_wrap_position(wrap_position as usize);
            pcb.set_end_position(0);
        }
        pcb
    }

    /// Reads the header value at `offset`. A short buffer reads as zero.
    fn read_u32(&self, offset: usize) -> usize {
        let mut bytes = [0u8; 4];
        if let Some(src) = self.buffer.get(offset..offset + 4) {
            bytes.copy_from_slice(src);
        }
        u32::from_ne_bytes(bytes) as usize
    }

    /// Writes the header value at `offset`. The value is truncated to 32 bits,
    /// as the C++ field is.
    fn write_u32(&mut self, offset: usize, value: usize) {
        let bytes = (value as u32).to_ne_bytes();
        if let Some(dst) = self.buffer.get_mut(offset..offset + 4) {
            dst.copy_from_slice(&bytes);
        }
    }

    fn total_written(&self) -> usize {
        self.read_u32(TOTAL_WRITTEN_OFFSET)
    }

    fn set_total_written(&mut self, value: usize) {
        self.write_u32(TOTAL_WRITTEN_OFFSET, value);
    }

    fn wrap_position(&self) -> usize {
        self.read_u32(WRAP_POSITION_OFFSET)
    }

    fn set_wrap_position(&mut self, value: usize) {
        self.write_u32(WRAP_POSITION_OFFSET, value);
    }

    fn end_position(&self) -> usize {
        self.read_u32(END_POSITION_OFFSET)
    }

    fn set_end_position(&mut self, value: usize) {
        self.write_u32(END_POSITION_OFFSET, value);
    }

    /// Returns the size of the data, which is the buffer without the header.
    fn data_size(&self) -> usize {
        self.buffer.len().saturating_sub(HEADER_SIZE)
    }

    /// Reads up to `buffer.len()` bytes that are not read yet, and returns how
    /// many bytes were read. It returns 0 when nothing is left to read.
    pub fn read(&mut self, buffer: &mut [u8]) -> usize {
        let total_written = self.total_written();
        if self.total_read >= total_written {
            return 0;
        }
        let data_size = self.data_size();
        let wrap_position = self.wrap_position();
        let mut read = 0usize;
        if self.position < wrap_position {
            let to_wrap_pos = wrap_position - self.position;
            let to_eow = total_written - self.total_read;
            let to_read = buffer.len().min(to_wrap_pos).min(to_eow);
            self.copy_data_to(&mut buffer[read..], self.position, to_read);
            self.position += to_read;
            self.total_read += to_read;
            read += to_read;
            if self.position == wrap_position && total_written == data_size {
                self.position = self.end_position();
            }
            if read >= buffer.len() {
                return read;
            }
            if read >= to_eow {
                return read;
            }
        }
        if self.position >= self.end_position() {
            let remaining_buffer_size = buffer.len() - read;
            let to_eof = data_size.saturating_sub(self.position);
            let to_eow = total_written - self.total_read;
            let to_read = remaining_buffer_size.min(to_eof).min(to_eow);
            self.copy_data_to(&mut buffer[read..], self.position, to_read);
            self.position += to_read;
            self.total_read += to_read;
            read += to_read;
            if self.position == data_size {
                self.position = self.wrap_position();
            }
            if read >= buffer.len() {
                return read;
            }
            if self.total_read >= total_written {
                return read;
            }
        }
        let remaining_buffer_size = buffer.len() - read;
        let to_eob = self.end_position().saturating_sub(self.position);
        let to_eow = total_written - self.total_read;
        let to_read = remaining_buffer_size.min(to_eob).min(to_eow);
        self.copy_data_to(&mut buffer[read..], self.position, to_read);
        self.position += to_read;
        self.total_read += to_read;
        read += to_read;
        read
    }

    /// Copies `count` bytes of the data, from `start`, into `dst`.
    fn copy_data_to(&self, dst: &mut [u8], start: usize, count: usize) {
        let data = self.buffer.get(HEADER_SIZE..).unwrap_or(&[]);
        if let Some(src) = data.get(start..start.saturating_add(count)) {
            copy_prefix(dst, src);
        }
    }

    /// Writes `buffer`. Data that does not fit after the wrap position
    /// replaces the oldest data.
    pub fn write(&mut self, buffer: &[u8]) {
        let data_size = self.data_size();
        let wrap_position = self.wrap_position();
        let cycle_size = data_size.saturating_sub(wrap_position);
        let mut input = buffer;
        if self.position < wrap_position {
            let space_left = wrap_position - self.position;
            let write_size = input.len().min(space_left);
            let (first, rest) = input.split_at(write_size);
            self.do_write(first);
            input = rest;
        }
        if input.len() > cycle_size {
            let skip = input.len() - cycle_size;
            input = input.get(skip..).unwrap_or(&[]);
            let offset = (self.position.saturating_sub(wrap_position) + skip)
                .checked_rem(cycle_size)
                .unwrap_or(0);
            self.position = wrap_position + offset;
        }
        self.do_write(input);
    }

    /// Writes `input` at the position, and wraps the position as needed.
    fn do_write(&mut self, input: &[u8]) {
        let data_size = self.data_size();
        let wrap_position = self.wrap_position();
        let total_written = (self.total_written() + input.len()).min(data_size);
        self.set_total_written(total_written);
        let mut input = input;
        while !input.is_empty() {
            let space_left = data_size.saturating_sub(self.position);
            let write_size = input.len().min(space_left);
            if write_size == 0 {
                // Only a header that the C++ code checks with DCHECK gets here.
                break;
            }
            self.copy_data_from(self.position, input.get(..write_size).unwrap_or(&[]));
            input = input.get(write_size..).unwrap_or(&[]);
            self.position += write_size;
            if self.position >= data_size {
                self.position = wrap_position;
            }
        }
        self.set_end_position(self.position);
    }

    /// Copies `src` into the data at `start`.
    fn copy_data_from(&mut self, start: usize, src: &[u8]) {
        let Some(data) = self.buffer.get_mut(HEADER_SIZE..) else {
            return;
        };
        if let Some(dst) = data.get_mut(start..start.saturating_add(src.len())) {
            dst.copy_from_slice(src);
        }
    }
}
