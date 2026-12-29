// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/shared_dictionary/shared_dictionary_document_request_metadata_result.h`.

/// `network::SharedDictionaryDocumentRequestMetadataResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SharedDictionaryDocumentRequestMetadataResult {
    kMetadataReady = 0,
    kMetadataPending = 1,
}

impl SharedDictionaryDocumentRequestMetadataResult {
    /// `kMaxValue`.
    pub const kMaxValue: Self = Self::kMetadataPending;
}
