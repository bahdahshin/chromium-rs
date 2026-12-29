// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/utility/safe_browsing/archive_analysis_delegate.h`.
//!
//! The reader and writer types come from `zip` and `third_party_unrar`, which
//! are not in any crate, so the trait takes them as associated types. The C++
//! `unique_ptr<ArchiveAnalysisDelegate>` of the nested delegate is `Box<Self>`
//! here: the nested delegate has the same type as its parent. The RAR methods
//! are in the trait whatever the build: the C++ declares them only under
//! `USE_UNRAR`.

use std::fs::File;

use super::zip_writer_delegate::SafeBrowsingZipWriterDelegate;

/// `safe_browsing::ArchiveAnalysisDelegate`.
pub trait ArchiveAnalysisDelegate {
    /// `zip::ReaderDelegate`.
    type ZipReaderDelegate;
    /// `SafeBrowsingZipWriterDelegate`.
    type ZipWriterDelegate: SafeBrowsingZipWriterDelegate;
    /// `third_party_unrar::RarReaderDelegate`.
    type RarReaderDelegate;
    /// `third_party_unrar::RarWriterDelegate`.
    type RarWriterDelegate;

    /// Creates a reader delegate for reading the ZIP archive.
    fn create_zip_reader_delegate(&self, file: File) -> Box<Self::ZipReaderDelegate>;

    /// Creates a writer delegate for writing extracted ZIP entries.
    fn create_zip_writer_delegate(&self, file: File) -> Box<Self::ZipWriterDelegate>;

    /// Creates a reader delegate for reading the RAR archive.
    fn create_rar_reader_delegate(&self, file: File) -> Box<Self::RarReaderDelegate>;

    /// Creates a writer delegate for writing extracted RAR entries.
    fn create_rar_writer_delegate(&self, file: File) -> Box<Self::RarWriterDelegate>;

    /// Creates a delegate for analyzing a nested archive extracted from the
    /// current one. Returns `None` if the nested archive cannot be handled,
    /// for example when header parsing fails.
    fn create_nested_delegate(&self, extracted_file: File) -> Option<Box<Self>>
    where
        Self: Sized;
}
