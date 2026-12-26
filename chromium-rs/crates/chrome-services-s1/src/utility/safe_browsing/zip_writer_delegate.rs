// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/utility/safe_browsing/zip_writer_delegate.h`.
//!
//! The C++ class also derives from `zip::WriterDelegate`, which is not in any
//! crate. Only the methods declared here are in this trait.

/// `safe_browsing::SafeBrowsingZipWriterDelegate`.
pub trait SafeBrowsingZipWriterDelegate {
    fn has_disk_error(&self) -> bool;

    fn file_length(&self) -> i64;

    /// The C++ default does nothing.
    fn close(&self) {}
}
