// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/api/file_handlers/non_native_file_system_delegate.h`.

use std::path::Path;

/// Delegate for extension APIs to hand tasks to a non-native file system on
/// Chrome OS. `Context` stands for `content::BrowserContext`.
pub trait NonNativeFileSystemDelegate<Context: ?Sized> {
    /// Checks whether `path` points to a non-local filesystem that requires
    /// special handling.
    fn is_under_non_native_local_path(&mut self, context: &Context, path: &Path) -> bool;

    /// Checks whether `path` points to a filesystem that requires special
    /// handling for retrieving mime types.
    fn has_non_native_mime_type_provider(&mut self, context: &Context, path: &Path) -> bool;

    /// Returns the mime type of the file at `path`, and sends the result to
    /// `callback`. The callback may run later.
    fn get_non_native_local_path_mime_type(
        &mut self,
        context: &Context,
        path: &Path,
        callback: Box<dyn FnOnce(Option<String>)>,
    );

    /// Checks whether `path` points to a non-local filesystem directory and
    /// calls `callback` with the result. The callback may run later.
    fn is_non_native_local_path_directory(
        &mut self,
        context: &Context,
        path: &Path,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// Ensures that a non-local file exists at `path`: does nothing if a file
    /// is already there, or creates one. Calls `callback` with a success value.
    /// The callback may run later.
    fn prepare_non_native_local_file_for_writable_app(
        &mut self,
        context: &Context,
        path: &Path,
        callback: Box<dyn FnOnce(bool)>,
    );
}
