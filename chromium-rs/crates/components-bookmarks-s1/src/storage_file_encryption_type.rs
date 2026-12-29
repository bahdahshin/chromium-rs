// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/common/storage_file_encryption_type.h`.

/// The type of encryption that is applied to the bookmarks data file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageFileEncryptionType {
    /// Clear text, no encryption.
    ClearText,
    /// Encryption is used.
    Encrypted,
}
