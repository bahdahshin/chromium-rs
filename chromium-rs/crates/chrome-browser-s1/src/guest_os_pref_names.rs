// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/guest_os/guest_os_pref_names.h` and `.cc`: the
//! names of the preferences of guest OSes (Crostini, Bruschetta and others)
//! and their registration.

use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_registry_syncable::SYNCABLE_OS_PREF;

/// Dictionary of filesystem paths mapped to the list of VMs that the paths are
/// shared with.
pub const GUEST_OS_PATHS_SHARED_TO_VMS: &str = "guest_os.paths_shared_to_vms";

/// Mapping of file extension to mime types for each VM/Container.
pub const GUEST_OS_MIME_TYPES: &str = "crostini.mime_types";

// GuestOsRegistry and GuestId
pub const VM_TYPE_KEY: &str = "vm_type";
pub const VM_NAME_KEY: &str = "vm_name";
pub const CONTAINER_NAME_KEY: &str = "container_name";

/// Registry of installed app for each VM/container.
pub const GUEST_OS_REGISTRY: &str = "crostini.registry";

// Keys for the `GUEST_OS_REGISTRY` Dictionary stored in prefs for each app.
pub const APP_DESKTOP_FILE_ID_KEY: &str = "desktop_file_id";
pub const APP_EXTENSIONS_KEY: &str = "extensions";
pub const APP_MIME_TYPES_KEY: &str = "mime_types";
pub const APP_KEYWORDS_KEY: &str = "keywords";
pub const APP_EXEC_KEY: &str = "exec";
pub const APP_EXECUTABLE_FILE_NAME_KEY: &str = "executable_file_name";
pub const APP_NAME_KEY: &str = "name";
pub const APP_NO_DISPLAY_KEY: &str = "no_display";
pub const APP_TERMINAL_KEY: &str = "terminal";
pub const APP_SCALED_KEY: &str = "scaled";
pub const APP_PACKAGE_ID_KEY: &str = "package_id";
pub const APP_STARTUP_WM_CLASS_KEY: &str = "startup_wm_class";
pub const APP_STARTUP_NOTIFY_KEY: &str = "startup_notify";
pub const APP_INSTALL_TIME_KEY: &str = "install_time";
pub const APP_LAST_LAUNCH_TIME_KEY: &str = "last_launch_time";

// GuestId
pub const GUEST_OS_CONTAINERS: &str = "crostini.containers";
pub const CONTAINER_CREATE_OPTIONS: &str = "crostini_create_options";
pub const CONTAINER_OS_VERSION_KEY: &str = "container_os_version";
pub const CONTAINER_OS_PRETTY_NAME_KEY: &str = "container_os_pretty_name";
/// SkColor used to assign badges to apps associated with this container.
pub const CONTAINER_COLOR_KEY: &str = "badge_color";
/// Whether or not this guest should show up in the terminal app.
pub const TERMINAL_SUPPORTED_KEY: &str = "terminal_supported";
/// The display name to use in the terminal.
pub const TERMINAL_LABEL: &str = "terminal_label";
/// Should the terminal show the disabled by enterprise policy icon.
pub const TERMINAL_POLICY_DISABLED: &str = "terminal_policy_disabled";
pub const CONTAINER_SHARED_VM_DEVICES_KEY: &str = "container_shared_vm_devices";
pub const BRUSCHETTA_CONFIG_ID: &str = "bruschetta_config_id";

// Terminal
/// Dictionary of terminal UI settings such as font style, colors, etc.
pub const GUEST_OS_TERMINAL_SETTINGS: &str = "crostini.terminal_settings";

pub const GUEST_OS_USB_NOTIFICATION_ENABLED: &str = "guest_os.usb_notification_enabled";
pub const GUEST_OS_USB_PERSISTENT_PASSTHROUGH_ENABLED: &str =
    "guest_os.usb_persistent_passthrough_enabled";
pub const GUEST_OS_USB_PERSISTENT_PASSTHROUGH_DEVICES: &str =
    "guest_os.usb_persistent_passthrough_devices";

/// Registers the profile preferences of guest OSes in `registry`.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_dictionary_pref(GUEST_OS_PATHS_SHARED_TO_VMS, 0);
    registry.register_dictionary_pref(GUEST_OS_MIME_TYPES, 0);
    registry.register_dictionary_pref(GUEST_OS_REGISTRY, 0);
    registry.register_list_pref(GUEST_OS_CONTAINERS, 0);
    registry.register_dictionary_pref(GUEST_OS_TERMINAL_SETTINGS, SYNCABLE_OS_PREF);
    registry.register_boolean_pref(GUEST_OS_USB_NOTIFICATION_ENABLED, true, 0);
    registry.register_boolean_pref(GUEST_OS_USB_PERSISTENT_PASSTHROUGH_ENABLED, true, 0);
    registry.register_dictionary_pref(GUEST_OS_USB_PERSISTENT_PASSTHROUGH_DEVICES, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_have_their_c_plus_plus_values() {
        assert_eq!(GUEST_OS_PATHS_SHARED_TO_VMS, "guest_os.paths_shared_to_vms");
        assert_eq!(GUEST_OS_MIME_TYPES, "crostini.mime_types");
        assert_eq!(VM_TYPE_KEY, "vm_type");
        assert_eq!(APP_DESKTOP_FILE_ID_KEY, "desktop_file_id");
        assert_eq!(APP_LAST_LAUNCH_TIME_KEY, "last_launch_time");
        assert_eq!(CONTAINER_COLOR_KEY, "badge_color");
        assert_eq!(TERMINAL_POLICY_DISABLED, "terminal_policy_disabled");
        assert_eq!(GUEST_OS_TERMINAL_SETTINGS, "crostini.terminal_settings");
        assert_eq!(
            GUEST_OS_USB_PERSISTENT_PASSTHROUGH_DEVICES,
            "guest_os.usb_persistent_passthrough_devices"
        );
    }

    #[test]
    fn register_profile_prefs_registers_every_pref() {
        let registry = PrefRegistrySimple::new();
        register_profile_prefs(&registry);
        assert_eq!(
            registry
                .registry()
                .get_registration_flags(GUEST_OS_TERMINAL_SETTINGS),
            SYNCABLE_OS_PREF
        );
        assert_eq!(
            registry
                .registry()
                .get_registration_flags(GUEST_OS_REGISTRY),
            0
        );
        assert_eq!(
            registry
                .registry()
                .get_registration_flags(GUEST_OS_CONTAINERS),
            0
        );
    }
}
