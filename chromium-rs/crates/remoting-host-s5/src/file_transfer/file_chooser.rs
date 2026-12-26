// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/file_transfer/file_chooser.h`.
//!
//! `FileChooser::Create()` is implemented per platform, outside this slice.

use std::path::PathBuf;

use remoting_base_s2::protocol::file_transfer_helpers::FileTransferResult;

/// `FileChooser::Result`: the chosen file, or an error. The user cancelling the
/// dialog is the `CANCELED` error type.
pub type Result = FileTransferResult<PathBuf>;

/// `FileChooser::ResultCallback`.
pub type ResultCallback = Box<dyn FnOnce(Result)>;

/// `remoting::FileChooser`: shows a dialog to choose a file.
pub trait FileChooser {
    /// Shows the file chooser dialog. May only be called once. If the dialog is
    /// destroyed while it is shown, the callback does not run.
    fn show(&mut self);
}
