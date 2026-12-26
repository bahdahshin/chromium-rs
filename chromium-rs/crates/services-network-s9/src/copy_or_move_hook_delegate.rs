// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `storage/browser/file_system/copy_or_move_hook_delegate.h` and `.cc`.
//!
//! `DCHECK_CALLED_ON_VALID_SEQUENCE` is not ported. The delegate is used on
//! the thread that makes it, and no sequence checker exists in this crate.

use components_safe_browsing_s6::file_error::FileError;
use storage_browser_s1::file_system_url::FileSystemURL;

/// `CopyOrMoveHookDelegate::ErrorAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorAction {
    /// `kDefault`: the default handling of the error. The base delegate
    /// returns it.
    Default,
    /// `kSkip`: the error is skipped, and the operation continues.
    Skip,
}

/// `CopyOrMoveHookDelegate::StatusCallback`, a `base::OnceCallback` that
/// gets the result of the hook.
pub type StatusCallback = Box<dyn FnOnce(FileError)>;

/// `CopyOrMoveHookDelegate::ErrorCallback`, a `base::OnceCallback` that gets
/// the action to take on an error.
pub type ErrorCallback = Box<dyn FnOnce(ErrorAction)>;

/// The hooks of a copy or move operation. Each default does what the C++
/// base class does: the operation goes on, and an error is not skipped.
pub trait CopyOrMoveHookDelegate {
    /// `is_composite_`: whether this is an instance of the composite delegate.
    fn is_composite(&self) -> bool;

    /// `OnBeginProcessFile`: called at the start of each copy or move of a
    /// file. The root directory also calls this, not `on_begin_process_directory`.
    fn on_begin_process_file(
        &self,
        _source_url: &FileSystemURL,
        _destination_url: &FileSystemURL,
        callback: StatusCallback,
    ) {
        callback(FileError::Ok);
    }

    /// `OnBeginProcessDirectory`: called at the start of each copy or move of a
    /// directory.
    fn on_begin_process_directory(
        &self,
        _source_url: &FileSystemURL,
        _destination_url: &FileSystemURL,
        callback: StatusCallback,
    ) {
        callback(FileError::Ok);
    }

    /// `OnProgress`: called during a file transfer, not for a same-filesystem
    /// move or a directory copy or move. `size` is the cumulative number of
    /// copied bytes of the current file.
    fn on_progress(
        &self,
        _source_url: &FileSystemURL,
        _destination_url: &FileSystemURL,
        _size: i64,
    ) {
    }

    /// `OnError`: called when an error happens. `callback` gets the action to
    /// take. `ErrorAction::Skip` skips the error and continues the operation.
    fn on_error(
        &self,
        _source_url: &FileSystemURL,
        _destination_url: &FileSystemURL,
        _error: FileError,
        callback: ErrorCallback,
    ) {
        callback(ErrorAction::Default);
    }

    /// `OnEndCopy`: called for each destination entry that has been copied,
    /// for files and directories. A cross-filesystem move calls it too.
    fn on_end_copy(&self, _source_url: &FileSystemURL, _destination_url: &FileSystemURL) {}

    /// `OnEndMove`: called for each entry that has been moved, for a
    /// same-filesystem move.
    fn on_end_move(&self, _source_url: &FileSystemURL, _destination_url: &FileSystemURL) {}

    /// `OnEndRemoveSource`: called for each source entry that has been removed
    /// from its source location, in a move.
    fn on_end_remove_source(&self, _source_url: &FileSystemURL) {}
}

/// `CopyOrMoveHookDelegate`: the base delegate, with the default behaviour of
/// [`CopyOrMoveHookDelegate`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BaseCopyOrMoveHookDelegate {
    is_composite: bool,
}

impl BaseCopyOrMoveHookDelegate {
    /// `CopyOrMoveHookDelegate(bool is_composite = false)`.
    pub fn new(is_composite: bool) -> Self {
        Self { is_composite }
    }
}

impl CopyOrMoveHookDelegate for BaseCopyOrMoveHookDelegate {
    fn is_composite(&self) -> bool {
        self.is_composite
    }
}
