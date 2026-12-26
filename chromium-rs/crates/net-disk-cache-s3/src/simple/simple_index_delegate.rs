// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/simple/simple_index_delegate.h`: the interface that
//! the simple cache index uses to doom entries.

use net_base_s3::completion_once_callback::CompletionOnceCallback;

/// `SimpleIndexDelegate`: dooms entries for the index.
pub trait SimpleIndexDelegate {
    /// `DoomEntries(entry_hashes, callback)`: dooms the entries of
    /// `entry_hashes`, and calls `callback` with the result later. The C++
    /// call may change `entry_hashes` in any way, so it is passed as `&mut`.
    fn doom_entries(&mut self, entry_hashes: &mut Vec<u64>, callback: CompletionOnceCallback);
}
