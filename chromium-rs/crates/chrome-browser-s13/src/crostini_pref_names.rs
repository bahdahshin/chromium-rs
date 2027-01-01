// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/crostini/crostini_pref_names.{h,cc}`.
//!
//! `RegisterProfilePrefs` registers the engagement prefs through
//! `guest_os::prefs::RegisterEngagementProfilePrefs`, which is in
//! `components-viz-s3`.

use components_prefs_s1::pref_registry_simple::{PrefRegistrySimple, DEFAULT_FLAGS};
use components_viz_s3::guest_os_prefs::register_engagement_profile_prefs;

/// `crostini::CrostiniArcAdbSideloadingUserAllowanceMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrostiniArcAdbSideloadingUserAllowanceMode {
    Disallow = 0,
    Allow = 1,
}

pub const CROSTINI_ENABLED: &str = "crostini.enabled";
pub const CROSTINI_SHARED_USB_DEVICES: &str = "crostini.shared_usb_devices";
pub const CROSTINI_MIC_ALLOWED: &str = "crostini.mic_allowed";
pub const CROSTINI_CREATE_OPTIONS_SHARE_PATHS_KEY: &str = "share_paths";
pub const CROSTINI_CREATE_OPTIONS_CONTAINER_USERNAME_KEY: &str = "container_username";
pub const CROSTINI_CREATE_OPTIONS_DISK_SIZE_BYTES_KEY: &str = "disk_size_bytes";
pub const CROSTINI_CREATE_OPTIONS_IMAGE_SERVER_URL_KEY: &str = "image_server_url";
pub const CROSTINI_CREATE_OPTIONS_IMAGE_ALIAS_KEY: &str = "image_alias";
pub const CROSTINI_CREATE_OPTIONS_USED_KEY: &str = "used";
pub const USER_CROSTINI_ALLOWED_BY_POLICY: &str = "crostini.user_allowed_by_policy";
pub const USER_CROSTINI_EXPORT_IMPORT_UI_ALLOWED_BY_POLICY: &str =
    "crostini.user_export_import_ui_allowed_by_policy";
pub const VM_MANAGEMENT_CLI_ALLOWED_BY_POLICY: &str =
    "crostini.vm_management_cli_allowed_by_policy";
pub const USER_CROSTINI_ROOT_ACCESS_ALLOWED_BY_POLICY: &str =
    "crostini.user_root_access_allowed_by_policy";
pub const CROSTINI_ANSIBLE_PLAYBOOK_FILE_PATH: &str = "crostini.ansible_playbook_file_path";
pub const CROSTINI_DEFAULT_CONTAINER_CONFIGURED: &str = "crostini.default_container_configured";
pub const CROSTINI_ARC_ADB_SIDELOADING_USER_PREF: &str = "crostini.arc_adb_sideloading.user_pref";
pub const CROSTINI_PORT_FORWARDING_ALLOWED_BY_POLICY: &str =
    "crostini.port_forwarding_allowed_by_policy";
pub const TERMINAL_SSH_ALLOWED_BY_POLICY: &str = "crostini.terminal_ssh_allowed_by_policy";
pub const REPORT_CROSTINI_USAGE_ENABLED: &str = "crostini.usage_reporting_enabled";
pub const CROSTINI_LAST_LAUNCH_TERMINA_COMPONENT_VERSION: &str = "crostini.last_launch.version";
pub const CROSTINI_LAST_LAUNCH_TERMINA_KERNEL_VERSION: &str =
    "crostini.last_launch.vm_kernel_version";
pub const CROSTINI_LAST_LAUNCH_TIME_WINDOW_START: &str = "crostini.last_launch.time_window_start";
pub const CROSTINI_LAST_DISK_SIZE: &str = "crostini.last_disk_size";
pub const CROSTINI_PORT_FORWARDING: &str = "crostini.port_forwarding.ports";
pub const ENGAGEMENT_PREFS_PREFIX: &str = "crostini.metrics";

/// `crostini::prefs::RegisterProfilePrefs`. The registered defaults are those
/// of the C++ file. The engagement prefs are registered by
/// `guest_os::prefs::RegisterEngagementProfilePrefs` with `ENGAGEMENT_PREFS_PREFIX`.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    let flags = DEFAULT_FLAGS;
    registry.register_boolean_pref(CROSTINI_ENABLED, false, flags);
    registry.register_list_pref(CROSTINI_PORT_FORWARDING, flags);
    registry.register_list_pref(CROSTINI_SHARED_USB_DEVICES, flags);
    registry.register_boolean_pref(CROSTINI_MIC_ALLOWED, false, flags);
    registry.register_boolean_pref(TERMINAL_SSH_ALLOWED_BY_POLICY, true, flags);
    registry.register_boolean_pref(REPORT_CROSTINI_USAGE_ENABLED, false, flags);
    registry.register_string_pref(CROSTINI_LAST_LAUNCH_TERMINA_COMPONENT_VERSION, "", flags);
    registry.register_string_pref(CROSTINI_LAST_LAUNCH_TERMINA_KERNEL_VERSION, "", flags);
    registry.register_int64_pref(CROSTINI_LAST_LAUNCH_TIME_WINDOW_START, 0, flags);
    registry.register_int64_pref(CROSTINI_LAST_DISK_SIZE, 0, flags);
    registry.register_boolean_pref(USER_CROSTINI_ALLOWED_BY_POLICY, true, flags);
    registry.register_boolean_pref(
        USER_CROSTINI_EXPORT_IMPORT_UI_ALLOWED_BY_POLICY,
        true,
        flags,
    );
    registry.register_boolean_pref(VM_MANAGEMENT_CLI_ALLOWED_BY_POLICY, true, flags);
    registry.register_boolean_pref(USER_CROSTINI_ROOT_ACCESS_ALLOWED_BY_POLICY, true, flags);
    registry.register_boolean_pref(CROSTINI_PORT_FORWARDING_ALLOWED_BY_POLICY, true, flags);
    registry.register_file_path_pref(
        CROSTINI_ANSIBLE_PLAYBOOK_FILE_PATH,
        std::path::Path::new(""),
        flags,
    );
    registry.register_boolean_pref(CROSTINI_DEFAULT_CONTAINER_CONFIGURED, false, flags);
    registry.register_integer_pref(
        CROSTINI_ARC_ADB_SIDELOADING_USER_PREF,
        CrostiniArcAdbSideloadingUserAllowanceMode::Disallow as i32,
        flags,
    );
    register_engagement_profile_prefs(registry, ENGAGEMENT_PREFS_PREFIX);
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_viz_s3::guest_os_prefs::K_ENGAGEMENT_TIME_DAY_ID;

    #[test]
    fn profile_prefs_include_engagement_prefs() {
        let registry = PrefRegistrySimple::new();
        register_profile_prefs(&registry);
        assert!(registry
            .registry()
            .get_registered_pref_type(CROSTINI_ENABLED)
            .is_some());
        let day_id = format!("{ENGAGEMENT_PREFS_PREFIX}{K_ENGAGEMENT_TIME_DAY_ID}");
        assert!(registry
            .registry()
            .get_registered_pref_type(&day_id)
            .is_some());
    }

    #[test]
    fn names_and_keys() {
        assert_eq!(CROSTINI_ENABLED, "crostini.enabled");
        assert_eq!(CROSTINI_CREATE_OPTIONS_USED_KEY, "used");
        assert_eq!(ENGAGEMENT_PREFS_PREFIX, "crostini.metrics");
        assert_eq!(CrostiniArcAdbSideloadingUserAllowanceMode::Allow as i32, 1);
    }
}
