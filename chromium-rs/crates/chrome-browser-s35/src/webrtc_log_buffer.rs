// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media/webrtc/webrtc_log_buffer.{h,cc}`.
//!
//! The buffer holds the WebRTC log of one session in a fixed array. It is first
//! written, then marked complete, and then read. The `PartialCircularBuffer`
//! keeps its state in the array itself, so [`WebRtcLogBuffer`] opens one for
//! each call instead of holding one: a Rust struct cannot hold a reference to
//! its own array.
//!
//! The C++ sequence checks and `DETACH_FROM_SEQUENCE` are not ported: the Rust
//! type has no sequence identity. The C++ destructor checks are inside
//! `#if DCHECK_IS_ON()`, and are not ported either.
//!
//! The size is the one for Linux and ChromeOS: 6 MB. The Android size (1 MB)
//! is not ported.

use components_dbus_s2::partial_circular_buffer::PartialCircularBuffer;

/// `kWebRtcLogSize` on Linux and ChromeOS: 6 MB. Android uses 1 MB, which is
/// not ported.
pub const WEBRTC_LOG_SIZE: usize = 6 * 1024 * 1024;

/// The write position wraps at half of the array, as the C++ constructor sets
/// with `sizeof(buffer_) / 2`.
const WRAP_POSITION: u32 = (WEBRTC_LOG_SIZE / 2) as u32;

/// `WebRtcLogBuffer`: a log that is written, then read.
pub struct WebRtcLogBuffer {
    buffer: Box<[u8]>,
    read_only: bool,
}

impl Default for WebRtcLogBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl WebRtcLogBuffer {
    /// `WebRtcLogBuffer()`: an empty buffer that accepts `log` calls.
    pub fn new() -> Self {
        let mut buffer = vec![0u8; WEBRTC_LOG_SIZE].into_boxed_slice();
        // Opening the buffer for writing clears it and sets its wrap position.
        let _opened = PartialCircularBuffer::with_wrap(&mut buffer, WRAP_POSITION, false);
        Self {
            buffer,
            read_only: false,
        }
    }

    /// `Log(message)`: appends `message` and a newline to the log.
    ///
    /// # Panics
    ///
    /// Panics if the log is complete (see [`WebRtcLogBuffer::set_complete`]).
    pub fn log(&mut self, message: &[u8]) {
        assert!(!self.read_only, "WebRtcLogBuffer::log after set_complete");
        let mut circular = PartialCircularBuffer::with_wrap(&mut self.buffer, WRAP_POSITION, true);
        circular.write(message);
        circular.write(b"\n");
    }

    /// `Read()`: a circular buffer for reading the log.
    ///
    /// Only valid after [`WebRtcLogBuffer::set_complete`]. The returned buffer
    /// borrows this log, so it must not outlive it.
    ///
    /// # Panics
    ///
    /// Panics if the log is not complete.
    pub fn read(&mut self) -> PartialCircularBuffer<'_> {
        assert!(self.read_only, "WebRtcLogBuffer::read before set_complete");
        PartialCircularBuffer::new(&mut self.buffer)
    }

    /// `SetComplete()`: switches the buffer to read-only mode. Later calls to
    /// [`WebRtcLogBuffer::log`] are not allowed.
    pub fn set_complete(&mut self) {
        debug_assert!(!self.read_only, "Already set? (programmer error)");
        self.read_only = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_then_read_returns_the_lines() {
        let mut log = WebRtcLogBuffer::new();
        log.log(b"first");
        log.log(b"second \xff");
        log.set_complete();

        let mut out = vec![0u8; 64];
        let count = log.read().read(&mut out);
        assert_eq!(&out[..count], b"first\nsecond \xff\n");
    }

    #[test]
    fn empty_log_reads_nothing() {
        let mut log = WebRtcLogBuffer::new();
        log.set_complete();
        let mut out = vec![0u8; 8];
        assert_eq!(log.read().read(&mut out), 0);
    }

    #[test]
    #[should_panic(expected = "after set_complete")]
    fn log_after_complete_panics() {
        let mut log = WebRtcLogBuffer::new();
        log.set_complete();
        log.log(b"late");
    }

    #[test]
    #[should_panic(expected = "before set_complete")]
    fn read_before_complete_panics() {
        let mut log = WebRtcLogBuffer::new();
        let _ = log.read();
    }
}
