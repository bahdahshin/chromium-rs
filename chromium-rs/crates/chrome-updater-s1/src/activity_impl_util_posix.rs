// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/activity_impl_util_posix.h`.
//!
//! The functions are implemented in `activity_impl_util_linux.cc`, which is not
//! in this crate. They are the [`ActivityUtilPosix`] trait, which the caller
//! supplies.

use std::path::{Path, PathBuf};

use crate::updater_scope::UpdaterScope;

/// The functions of `activity_impl_util_posix.h`.
pub trait ActivityUtilPosix {
    /// `GetHomeDirPaths(scope)`: the home directories of the users in `scope`.
    fn get_home_dir_paths(&self, scope: UpdaterScope) -> Vec<PathBuf>;

    /// `GetActiveFile(home_dir, id)`: the active file of the app `id` in
    /// `home_dir`, or `None` if `id` is not a valid file name.
    fn get_active_file(&self, home_dir: &Path, id: &str) -> Option<PathBuf>;
}
