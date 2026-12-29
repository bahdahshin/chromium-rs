// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Config directories of the host. Ports `remoting/base/branding.{h,cc}`.
//!
//! The Windows constants and `GetPerUserDataDir` are not ported: they are
//! only compiled for Windows.

use std::path::PathBuf;

use crate::file_path_util_linux::{
    get_multi_process_host_global_config_dir, get_per_user_config_dir,
};
use crate::sys;
use crate::username::{get_network_process_username, get_username};

/// Returns the directory for config files of the chromoting host. Processes
/// run as root, and the network process, use the global config directory.
/// Other processes use the per-user config directory.
pub fn get_config_dir() -> PathBuf {
    if sys::getuid() == Some(0) || get_username() == get_network_process_username() {
        // Processes run as root:
        //     daemon process,
        //     elevated native messaging host (for managing multi-process host)
        // Processes run as network user: network process
        get_multi_process_host_global_config_dir()
    } else {
        // Other processes:
        //     single-process host,
        //     desktop process,
        //     user launched processes (e.g. remoting-webauthn),
        //     unelevated native messaging host (for managing single-process host)
        get_per_user_config_dir()
    }
}
