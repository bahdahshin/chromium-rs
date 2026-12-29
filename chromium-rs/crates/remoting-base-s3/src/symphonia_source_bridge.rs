// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/symphonia_source_bridge.h`.
//!
//! The C++ class is the interface that the Rust symphonia library calls. Here
//! it is a trait. `rust::Slice<uint8_t>` is `&mut [u8]`.

/// A byte source that symphonia reads and seeks.
pub trait SymphoniaSourceBridge {
    /// Reads up to `buf.len()` bytes into `buf`. Returns the number of bytes
    /// read (0 at the end of the data), or -1 on a read error.
    fn read(&mut self, buf: &mut [u8]) -> i64;

    /// Seeks to the absolute byte position `pos`. Returns true on success.
    fn seek(&mut self, pos: u64) -> bool;

    /// Returns the current byte position within the source.
    fn get_position(&self) -> u64;

    /// Returns the total length in bytes, or -1 if it is unknown or the
    /// source is streaming.
    fn get_length(&self) -> i64;

    /// Returns whether the source supports seeking.
    fn is_seekable(&self) -> bool;
}
