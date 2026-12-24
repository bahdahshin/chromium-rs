// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Writer delegates for the WebM muxer, after `media/muxers/file_webm_muxer_delegate.cc`,
//! `live_webm_muxer_delegate.cc` and `memory_webm_muxer_delegate.cc`.
//!
//! libwebm drives these through its `IMkvWriter` interface. This module ports
//! the part that the delegates decide: the segment mode, the position, and
//! what happens to each write. The libwebm `Segment` object itself is not
//! ported; `SegmentConfig` carries the settings that `InitSegment` applies to it.

use crate::mp4_muxer_context::WriteDataCallback;

/// The segment mode that `InitSegment` sets on libwebm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentMode {
    /// Seekable output that is finalized at the end.
    File,
    /// Output that is never seeked back to.
    Live,
}

/// What `InitSegment` tells libwebm about the segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentConfig {
    pub mode: SegmentMode,
    /// Whether the cues (seek index) are written.
    pub output_cues: bool,
}

/// The position of a delegate, as libwebm sees it.
///
/// `None` means the position overflowed. The C++ `CheckedNumeric` is then
/// invalid, and `ValueOrDie` crashes. Here the caller gets `None` instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebmPosition(Option<i64>);

impl WebmPosition {
    pub const fn new() -> Self {
        Self(Some(0))
    }

    pub fn get(self) -> Option<i64> {
        self.0
    }

    pub fn set(&mut self, position: i64) {
        self.0 = Some(position);
    }

    /// Adds `len` bytes to the position. This is the work `Delegate::Write`
    /// does after `DoWrite`, whatever `DoWrite` returned.
    pub fn advance(&mut self, len: u32) {
        self.0 = self.0.and_then(|p| p.checked_add(i64::from(len)));
    }
}

impl Default for WebmPosition {
    fn default() -> Self {
        Self::new()
    }
}

/// The part of `WebmMuxer::Delegate` that the three delegates implement.
pub trait WebmMuxerDelegate {
    /// The segment settings that `InitSegment` applies.
    fn segment_config(&self) -> SegmentConfig;

    /// The current position. See `WebmPosition`.
    fn position(&self) -> Option<i64>;

    /// Sets the position. Returns 0 on success, -1 if it cannot be set.
    fn set_position(&mut self, position: i64) -> i32;

    /// Whether libwebm may seek back.
    fn seekable(&self) -> bool;

    /// Called before libwebm writes an element. The default does nothing.
    fn element_start_notify(&mut self, _element_id: u64, _position: i64) {}

    /// Writes `buf`. Returns 0 on success, -1 otherwise.
    fn do_write(&mut self, buf: &[u8]) -> i32;

    /// Called by libwebm for each write. Runs `do_write`, then moves the
    /// position on by the length of `buf`, whatever the result was.
    fn write(&mut self, buf: &[u8]) -> i32;
}

/// Seekable file output. The file is a trait so that it can be faked.
pub trait WebmFile {
    /// Moves to `position` from the start of the file.
    fn seek_from_begin(&mut self, position: i64);

    /// Writes `buf` at the current position. Returns false on failure.
    fn write_at_current_pos_and_check(&mut self, buf: &[u8]) -> bool;
}

/// Delegate that writes a seekable WebM file.
pub struct FileWebmMuxerDelegate<F: WebmFile> {
    webm_file: F,
    position: WebmPosition,
}

impl<F: WebmFile> FileWebmMuxerDelegate<F> {
    /// `webm_file` must already be open for writing.
    pub fn new(webm_file: F) -> Self {
        Self {
            webm_file,
            position: WebmPosition::new(),
        }
    }
}

impl<F: WebmFile> WebmMuxerDelegate for FileWebmMuxerDelegate<F> {
    fn segment_config(&self) -> SegmentConfig {
        // Cues are written so that video players can seek to any time.
        SegmentConfig {
            mode: SegmentMode::File,
            output_cues: true,
        }
    }

    fn position(&self) -> Option<i64> {
        self.position.get()
    }

    fn set_position(&mut self, position: i64) -> i32 {
        self.position.set(position);
        self.webm_file.seek_from_begin(position);
        0
    }

    fn seekable(&self) -> bool {
        true
    }

    fn do_write(&mut self, buf: &[u8]) -> i32 {
        if self.webm_file.write_at_current_pos_and_check(buf) {
            0
        } else {
            -1
        }
    }

    fn write(&mut self, buf: &[u8]) -> i32 {
        let result = self.do_write(buf);
        self.position.advance(buf_len_u32(buf));
        result
    }
}

/// Delegate for live output. It is not seekable, so the output is sent as it
/// is written.
pub struct LiveWebmMuxerDelegate {
    write_data_callback: WriteDataCallback,
    position: WebmPosition,
}

impl LiveWebmMuxerDelegate {
    pub fn new(write_data_callback: WriteDataCallback) -> Self {
        Self {
            write_data_callback,
            position: WebmPosition::new(),
        }
    }
}

impl WebmMuxerDelegate for LiveWebmMuxerDelegate {
    fn segment_config(&self) -> SegmentConfig {
        SegmentConfig {
            mode: SegmentMode::Live,
            output_cues: false,
        }
    }

    fn position(&self) -> Option<i64> {
        self.position.get()
    }

    fn set_position(&mut self, _position: i64) -> i32 {
        // The stream is not seekable, so the position cannot be set.
        -1
    }

    fn seekable(&self) -> bool {
        false
    }

    fn do_write(&mut self, buf: &[u8]) -> i32 {
        (self.write_data_callback)(buf);
        0
    }

    fn write(&mut self, buf: &[u8]) -> i32 {
        let result = self.do_write(buf);
        self.position.advance(buf_len_u32(buf));
        result
    }
}

/// Delegate that keeps a seekable copy of the WebM data in memory.
///
/// When the delegate is dropped, the whole buffer is given to the callback.
/// `flush_and_disable_seeking` gives the data out early, and then the output
/// is append only.
pub struct MemoryWebmMuxerDelegate {
    buffer: Vec<u8>,
    write_data_callback: WriteDataCallback,
    /// Runs once, when the first data is written.
    started_callback: Option<Box<dyn FnOnce()>>,
    seeking_allowed: bool,
    position: WebmPosition,
}

impl MemoryWebmMuxerDelegate {
    pub fn new(
        write_data_callback: WriteDataCallback,
        started_callback: Option<Box<dyn FnOnce()>>,
    ) -> Self {
        Self {
            buffer: Vec::new(),
            write_data_callback,
            started_callback,
            seeking_allowed: true,
            position: WebmPosition::new(),
        }
    }

    /// Gives the data buffered so far to the callback and stops seeking. The
    /// delegate then behaves like the live one. Duration is no longer written,
    /// and cues go at the end, not at the start.
    ///
    /// Nothing is given out if no data has been written yet.
    pub fn flush_and_disable_seeking(&mut self) {
        self.seeking_allowed = false;
        if self.started_callback.is_some() {
            return;
        }
        (self.write_data_callback)(&self.buffer);
        self.buffer.clear();
    }

    /// Returns the buffered data. Test helper.
    pub fn buffer_for_testing(&self) -> &[u8] {
        &self.buffer
    }
}

impl Drop for MemoryWebmMuxerDelegate {
    fn drop(&mut self) {
        (self.write_data_callback)(&self.buffer);
    }
}

impl WebmMuxerDelegate for MemoryWebmMuxerDelegate {
    fn segment_config(&self) -> SegmentConfig {
        SegmentConfig {
            mode: SegmentMode::File,
            output_cues: true,
        }
    }

    fn position(&self) -> Option<i64> {
        self.position.get()
    }

    fn set_position(&mut self, position: i64) -> i32 {
        if !self.seeking_allowed {
            return -1;
        }
        self.position.set(position);
        0
    }

    fn seekable(&self) -> bool {
        self.seeking_allowed
    }

    fn do_write(&mut self, buf: &[u8]) -> i32 {
        if let Some(started) = self.started_callback.take() {
            started();
        }
        // Once seeking is off, data always goes to the end.
        if !self.seeking_allowed {
            self.buffer.extend_from_slice(buf);
            return 0;
        }
        let Some(position) = self.position.get().and_then(|p| usize::try_from(p).ok()) else {
            return -1;
        };
        if position == self.buffer.len() {
            self.buffer.extend_from_slice(buf);
            return 0;
        }
        // Overwrite in place. The C++ code CHECKs that the range is inside the
        // buffer; a range that is not is reported as -1 here.
        let Some(end) = position.checked_add(buf.len()) else {
            return -1;
        };
        match self.buffer.get_mut(position..end) {
            Some(dst) => {
                dst.copy_from_slice(buf);
                0
            }
            None => -1,
        }
    }

    fn write(&mut self, buf: &[u8]) -> i32 {
        let result = self.do_write(buf);
        self.position.advance(buf_len_u32(buf));
        result
    }
}

/// The length of `buf` as libwebm reports it, a 32-bit value. Longer writes
/// are cut off, as the `uint32` parameter of `Write` does.
fn buf_len_u32(buf: &[u8]) -> u32 {
    u32::try_from(buf.len()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    fn recording_callback() -> (WriteDataCallback, Rc<RefCell<Vec<Vec<u8>>>>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&calls);
        let callback: WriteDataCallback = Box::new(move |data: &[u8]| {
            sink.borrow_mut().push(data.to_vec());
        });
        (callback, calls)
    }

    #[test]
    fn live_delegate_forwards_writes_and_is_not_seekable() {
        let (callback, calls) = recording_callback();
        let mut delegate = LiveWebmMuxerDelegate::new(callback);
        assert_eq!(
            delegate.segment_config(),
            SegmentConfig {
                mode: SegmentMode::Live,
                output_cues: false
            }
        );
        assert!(!delegate.seekable());
        assert_eq!(delegate.write(b"abc"), 0);
        assert_eq!(delegate.position(), Some(3));
        assert_eq!(delegate.set_position(0), -1);
        assert_eq!(delegate.position(), Some(3));
        assert_eq!(calls.borrow().as_slice(), &[b"abc".to_vec()]);
    }

    #[test]
    fn memory_delegate_appends_and_overwrites_at_position() {
        let (callback, calls) = recording_callback();
        let mut delegate = MemoryWebmMuxerDelegate::new(callback, None);
        assert!(delegate.seekable());
        assert_eq!(delegate.write(b"abcd"), 0);
        assert_eq!(delegate.position(), Some(4));
        assert_eq!(delegate.set_position(1), 0);
        assert_eq!(delegate.write(b"XY"), 0);
        assert_eq!(delegate.buffer_for_testing(), b"aXYd");
        assert_eq!(delegate.position(), Some(3));
        // Writing past the end is an error here. The C++ code would crash.
        assert_eq!(delegate.set_position(3), 0);
        assert_eq!(delegate.write(b"zzz"), -1);
        drop(delegate);
        // The callback gets the whole buffer when the delegate is dropped.
        assert_eq!(calls.borrow().as_slice(), &[b"aXYd".to_vec()]);
    }

    #[test]
    fn memory_delegate_flush_disables_seeking() {
        let (callback, calls) = recording_callback();
        let mut delegate = MemoryWebmMuxerDelegate::new(callback, None);
        assert_eq!(delegate.write(b"ab"), 0);
        delegate.flush_and_disable_seeking();
        assert!(!delegate.seekable());
        assert_eq!(delegate.set_position(0), -1);
        assert_eq!(delegate.write(b"cd"), 0);
        assert_eq!(delegate.buffer_for_testing(), b"cd");
        assert_eq!(calls.borrow()[0], b"ab".to_vec());
    }

    #[test]
    fn memory_delegate_flush_before_start_keeps_data() {
        let (callback, calls) = recording_callback();
        let started = Rc::new(RefCell::new(false));
        let flag = Rc::clone(&started);
        let mut delegate = MemoryWebmMuxerDelegate::new(
            callback,
            Some(Box::new(move || *flag.borrow_mut() = true)),
        );
        // No data has been written, so nothing is given out.
        delegate.flush_and_disable_seeking();
        assert!(calls.borrow().is_empty());
        assert!(!*started.borrow());
        assert!(!delegate.seekable());
    }

    #[test]
    fn memory_delegate_runs_started_callback_on_first_write() {
        let (callback, _calls) = recording_callback();
        let started = Rc::new(RefCell::new(0));
        let counter = Rc::clone(&started);
        let mut delegate = MemoryWebmMuxerDelegate::new(
            callback,
            Some(Box::new(move || *counter.borrow_mut() += 1)),
        );
        assert_eq!(delegate.write(b"a"), 0);
        assert_eq!(delegate.write(b"b"), 0);
        assert_eq!(*started.borrow(), 1);
    }
}
