// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/file_observers.h`.
//!
//! The C++ interfaces take a `storage::FileSystemURL`, which is not in this crate.
//! Each trait takes it as a type parameter `U`, so the caller chooses the type.
//!
//! `AddRef` and `Release` are the reference counts of the C++ objects. Rust owns
//! the observers with `Rc` or `Arc`, so they do nothing here. They are kept as
//! default methods, so that a C++-style caller can still call them.

/// `storage::FileUpdateObserver`: told when the size of a file changes.
pub trait FileUpdateObserver<U> {
    /// `AddRef`: nothing. Reference counts are kept by `Rc` or `Arc`.
    fn add_ref(&self) {}

    /// `Release`: nothing. Reference counts are kept by `Rc` or `Arc`.
    fn release(&self) {}

    /// `Disable`: stops the observer from being told anything more.
    fn disable(&mut self);

    /// `OnStartUpdate`: an update of `url` starts.
    fn on_start_update(&mut self, url: &U);

    /// `OnUpdate`: the size of `url` changes by `delta` bytes.
    fn on_update(&mut self, url: &U, delta: i64);

    /// `OnEndUpdate`: an update of `url` ends.
    fn on_end_update(&mut self, url: &U);
}

/// `storage::FileAccessObserver`: told when a file is accessed.
pub trait FileAccessObserver<U> {
    /// `AddRef`: nothing. Reference counts are kept by `Rc` or `Arc`.
    fn add_ref(&self) {}

    /// `Release`: nothing. Reference counts are kept by `Rc` or `Arc`.
    fn release(&self) {}

    /// `Disable`: stops the observer from being told anything more.
    fn disable(&mut self);

    /// `OnAccess`: `url` is accessed.
    fn on_access(&mut self, url: &U);
}

/// `storage::FileChangeObserver`: told when files and directories are created,
/// removed or changed.
pub trait FileChangeObserver<U> {
    /// `AddRef`: nothing. Reference counts are kept by `Rc` or `Arc`.
    fn add_ref(&self) {}

    /// `Release`: nothing. Reference counts are kept by `Rc` or `Arc`.
    fn release(&self) {}

    /// `Disable`: stops the observer from being told anything more.
    fn disable(&mut self);

    /// `OnCreateFile`: a file is created at `url`.
    fn on_create_file(&mut self, url: &U);

    /// `OnCreateFileFrom`: a file is created at `url` as a copy of `src`.
    fn on_create_file_from(&mut self, url: &U, src: &U);

    /// `OnMoveFileFrom`: a file is moved from `src` to `url`.
    fn on_move_file_from(&mut self, url: &U, src: &U);

    /// `OnRemoveFile`: the file at `url` is removed.
    fn on_remove_file(&mut self, url: &U);

    /// `OnModifyFile`: the file at `url` is modified.
    fn on_modify_file(&mut self, url: &U);

    /// `OnCreateDirectory`: a directory is created at `url`.
    fn on_create_directory(&mut self, url: &U);

    /// `OnRemoveDirectory`: the directory at `url` is removed.
    fn on_remove_directory(&mut self, url: &U);
}
