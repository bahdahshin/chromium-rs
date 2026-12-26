// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/copy_or_move_file_validator.h`.
//!
//! The C++ uses `storage::FileSystemURL` and `base::File::Error`, which are not
//! ported in any crate. The validator and its factory take the URL as the type
//! parameter `U`, and the error as the type parameter `E`.

use std::path::Path;

/// `CopyOrMoveFileValidator`: checks a source file before it is copied or moved
/// to its final destination.
pub trait CopyOrMoveFileValidator<E> {
    /// Called on a source file before copying or moving to the final destination.
    /// `result_callback` is called with the result when validation completes. A
    /// result of `base::File::FILE_OK` means the file validated.
    fn start_pre_write_validation(&mut self, result_callback: Box<dyn FnOnce(E)>);
}

/// `CopyOrMoveFileValidatorFactory`.
pub trait CopyOrMoveFileValidatorFactory<U, E> {
    /// Returns a validator. It must always be non-null, which a `Box` ensures.
    /// `src_url` is needed in addition to `platform_path`, because in the
    /// obfuscated file system case `platform_path` is an obfuscated filename and
    /// extension.
    fn create_copy_or_move_file_validator(
        &self,
        src_url: &U,
        platform_path: &Path,
    ) -> Box<dyn CopyOrMoveFileValidator<E>>;
}
