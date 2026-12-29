// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Directories of the Linux host. Ports `remoting/base/file_path_util_linux.{h,cc}`.

use std::path::PathBuf;

use crate::sys;

const CHROME_REMOTE_DESKTOP_DIR: &str = "chrome-remote-desktop";

/// The directory for the persistent state of the multi-process host.
pub fn get_var_lib_dir() -> PathBuf {
    PathBuf::from("/var/lib").join(CHROME_REMOTE_DESKTOP_DIR)
}

/// The directory for runtime state that must not persist across reboots. Only
/// root can write to it.
pub fn get_run_dir() -> PathBuf {
    PathBuf::from("/run").join(CHROME_REMOTE_DESKTOP_DIR)
}

/// The directory of the host config file of the multi-process host. Only
/// root can read it.
pub fn get_multi_process_host_global_config_dir() -> PathBuf {
    PathBuf::from("/etc").join(CHROME_REMOTE_DESKTOP_DIR)
}

/// The per-user chromoting config directory, in the home directory of the login user.
pub fn get_per_user_config_dir() -> PathBuf {
    sys::get_home_dir().join(get_per_user_config_relative_dir())
}

/// The same as `get_per_user_config_dir`, relative to the home directory.
pub fn get_per_user_config_relative_dir() -> PathBuf {
    PathBuf::from(".config").join(CHROME_REMOTE_DESKTOP_DIR)
}
