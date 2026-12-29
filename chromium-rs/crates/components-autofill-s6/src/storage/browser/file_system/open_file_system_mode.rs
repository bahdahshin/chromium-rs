// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/open_file_system_mode.h`.

/// `OpenFileSystemMode`: whether opening a file system creates it when it does
/// not exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenFileSystemMode {
    CreateIfNonexistent,
    FailIfNonexistent,
}
