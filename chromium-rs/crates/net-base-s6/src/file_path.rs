// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A minimal `base::FilePath` for POSIX, with the one accessor that
//! `filename_util` needs.
//!
//! `base/files/file_path.h` is not ported in any crate. On POSIX a `FilePath`
//! is a byte string that may not be UTF-8, so the value is a `Vec<u8>`. The
//! methods of the C++ class that paths are built and split with (`Append`,
//! `DirName`, `BaseName` and the rest) are not here, because no code in this
//! crate calls them yet.

/// `base::FilePath` on POSIX: the path as bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilePath {
    value: Vec<u8>,
}

impl FilePath {
    /// Makes a path from its bytes, as `base::FilePath(std::string)` does.
    pub fn new(value: Vec<u8>) -> Self {
        Self { value }
    }

    /// Returns the bytes of the path, as `FilePath::value()` does.
    pub fn value(&self) -> &[u8] {
        &self.value
    }

    /// Returns true if the path has no bytes, as `FilePath::empty()` does.
    pub fn is_empty(&self) -> bool {
        self.value.is_empty()
    }
}
