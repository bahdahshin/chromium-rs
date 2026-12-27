// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/dbus/constants/dbus_paths.{h,cc}`: the path keys of the
//! D-Bus module, for `base::PathService`.

use std::path::{Path, PathBuf};

use crate::path_service;
use crate::sys_info::is_running_on_chrome_os;

/// The first key of the D-Bus paths.
pub const PATH_START: i32 = 7200;
/// The directory where the session_manager stores the user policy keys.
pub const DIR_USER_POLICY_KEYS: i32 = 7201;
/// The full path to the owner key file.
pub const FILE_OWNER_KEY: i32 = 7202;
/// The full path to the install attributes file.
pub const FILE_INSTALL_ATTRIBUTES: i32 = 7203;
/// The path to the rmad executable, used to determine if the RMA flow is
/// supported on the device.
pub const FILE_RMAD_SERVICE_EXECUTABLE: i32 = 7204;
/// The path to the rmad state file, used to determine if the device is currently
/// in RMA.
pub const FILE_RMAD_SERVICE_STATE: i32 = 7205;
/// The end of the D-Bus paths.
pub const PATH_END: i32 = 7206;

const DEFAULT_USER_POLICY_KEYS_DIR: &str = "/run/user_policy";
const OWNER_KEY_FILE_NAME: &str = "/var/lib/devicesettings/owner.key";
const INSTALL_ATTRIBUTES_FILE_NAME: &str = "/run/lockbox/install_attributes.pb";
const DEVICE_RMAD_SERVICE_EXECUTABLE: &str = "/usr/sbin/rmad";
const DEVICE_RMAD_SERVICE_STATE: &str = "/mnt/stateful_partition/unencrypted/rma-data/state";

/// The default value of each key, as `PathProvider` gives it.
fn path_provider(key: i32) -> Option<PathBuf> {
    let path = match key {
        DIR_USER_POLICY_KEYS => DEFAULT_USER_POLICY_KEYS_DIR,
        FILE_OWNER_KEY => OWNER_KEY_FILE_NAME,
        FILE_INSTALL_ATTRIBUTES => INSTALL_ATTRIBUTES_FILE_NAME,
        FILE_RMAD_SERVICE_EXECUTABLE => DEVICE_RMAD_SERVICE_EXECUTABLE,
        FILE_RMAD_SERVICE_STATE => DEVICE_RMAD_SERVICE_STATE,
        _ => return None,
    };
    Some(PathBuf::from(path))
}

/// Registers the provider of the path keys above.
pub fn register_path_provider() {
    path_service::register_provider(path_provider, PATH_START, PATH_END);
}

/// Overrides some of the paths above, so that the stub files, which are
/// relative to `stubs_dir`, can be used when not running on Chrome OS.
///
/// # Panics
///
/// Panics when running on Chrome OS, as the C++ `CHECK` does.
pub fn register_stub_path_overrides(stubs_dir: &Path) {
    assert!(
        !is_running_on_chrome_os(),
        "stub path overrides are not for Chrome OS"
    );
    // The stub paths are used so that enrollment and cloud policy work on
    // Linux. An absolute path that cannot be made is empty, as in C++.
    let parent = std::fs::canonicalize(stubs_dir).unwrap_or_default();
    path_service::override_path(DIR_USER_POLICY_KEYS, parent.join("stub_user_policy"));
    // The C++ call is OverrideAndCreateIfNeeded with create=false, which only
    // overrides the path.
    path_service::override_path(FILE_OWNER_KEY, parent.join("stub_owner.key"));
    path_service::override_path(
        FILE_INSTALL_ATTRIBUTES,
        parent.join("stub_install_attributes.pb"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_gives_default_paths() {
        assert_eq!(
            path_provider(FILE_OWNER_KEY),
            Some(PathBuf::from("/var/lib/devicesettings/owner.key"))
        );
        assert_eq!(path_provider(PATH_START), None);
    }
}
