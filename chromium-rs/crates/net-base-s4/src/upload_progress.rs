// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/upload_progress.h`.

/// How far an upload has got, and its total size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UploadProgress {
    size: u64,
    position: u64,
}

impl UploadProgress {
    /// Creates a progress of zero of zero.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a progress at `position` out of `size`.
    pub fn from_position_and_size(position: u64, size: u64) -> Self {
        Self { size, position }
    }

    /// The total size of the upload.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// The number of bytes sent so far.
    pub fn position(&self) -> u64 {
        self.position
    }
}
