// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Interfaces of a single-producer, single-consumer FIFO buffer of bytes.
//! Ports `remoting/base/fifo_buffer.h`.

/// 64 KB: about 340 ms of audio at 48 kHz, 2 channels and 16 bits per sample.
pub const DEFAULT_FIFO_BUFFER_CAPACITY: usize = 64 * 1024;

/// `FifoBufferWriter::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FifoBufferWriteResult {
    /// The entire span was written.
    Success,
    /// Not enough space. Nothing was written, so that frame alignment is kept.
    Full,
    /// The buffer is closed or failed. Nothing was written.
    Failed,
}

/// Writes to a FIFO buffer of bytes.
pub trait FifoBufferWriter {
    /// Appends `data` to the buffer, all or nothing: if there is not enough
    /// space for all of it, nothing is written and `Full` is returned.
    fn write(&mut self, data: &[u8]) -> FifoBufferWriteResult;
}

/// Reads from a FIFO buffer of bytes. `None` means the buffer is closed.
pub trait FifoBufferReader {
    /// Reads data into `destination`. Returns the number of bytes read.
    fn read(&mut self, destination: &mut [u8]) -> Option<usize>;

    /// Discards up to `bytes` from the buffer. Returns the number discarded.
    fn skip(&mut self, bytes: usize) -> Option<usize>;

    /// Resets the buffer to its initial state.
    fn clear(&mut self);

    /// Returns the number of bytes in the buffer.
    fn get_buffered_bytes(&self) -> Option<usize>;
}
