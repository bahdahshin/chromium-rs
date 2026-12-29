// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/unzipper.h`, an interface.

use std::path::Path;

/// `Unzipper::UnzipCompleteCallback`: true on success.
pub type UnzipCompleteCallback = Box<dyn FnOnce(bool)>;

/// `Unzipper`.
pub trait Unzipper {
    /// Unzips `zip_file` into `destination`.
    fn unzip(&mut self, zip_file: &Path, destination: &Path, callback: UnzipCompleteCallback);

    /// Decodes `xz_file` into `destination`, then calls `callback` with true if
    /// and only if the operation succeeds. Returns a cancellation callback,
    /// which can run on any sequence.
    fn decode_xz(
        &mut self,
        xz_file: &Path,
        destination: &Path,
        callback: UnzipCompleteCallback,
    ) -> Box<dyn FnOnce()>;
}

/// `UnzipperFactory`.
pub trait UnzipperFactory {
    fn create(&self) -> Box<dyn Unzipper>;
}
