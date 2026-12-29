// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/file_block.h`: the interface for one block
//! of data stored in a block file, of any type or size.

/// `FileBlock`: loads and stores a block from disk.
pub trait FileBlock {
    /// `as_span()`: where the data is stored. C++ returns a mutable span from a
    /// const method, so this takes `&mut self`.
    fn as_span(&mut self) -> &mut [u8];

    /// `offset()`: the file offset of this block.
    fn offset(&self) -> i32;
}
