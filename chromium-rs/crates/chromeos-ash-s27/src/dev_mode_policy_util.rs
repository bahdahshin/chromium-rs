// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/policy/dev_mode/dev_mode_policy_util.cc`.

use ash_constants_s1::ash_switches::DISALLOW_POLICY_BLOCK_DEV_MODE;
use chromium_base::command_line::CommandLine;
use chromium_proto::components::policy::proto::chrome_device_policy::ChromeDeviceSettingsProto;
use chromium_proto::components::policy::proto::device_management_backend::{
    PolicyData, PolicyFetchResponse,
};
use chromium_proto::wire::Message;

/// The device-policy part of `base::SysInfo` that this file uses:
/// `SysInfo::CrashIfChromeOSNonTestImage()`. It is an operating system call, so
/// the caller supplies it.
pub trait ChromeOsImage {
    /// Panics on a Chrome OS image that is not a test image. Does nothing
    /// elsewhere.
    fn crash_if_chromeos_non_test_image(&self);
}

/// Interprets `policy_fetch_response` as a device policy fetch response.
/// Returns true if `DeviceBlockDevmode` is set to true in the parsed device
/// policy. Returns false if any embedded layer (PolicyData or
/// ChromeDeviceSettingsProto) could not be parsed.
///
/// This is the C++ overload that takes a `PolicyFetchResponse`.
pub fn get_device_block_dev_mode_policy_value_from_fetch_response(
    policy_fetch_response: &PolicyFetchResponse,
) -> bool {
    let Ok(policy_data) = PolicyData::decode(policy_fetch_response.policy_data()) else {
        return false;
    };
    let Ok(payload) = ChromeDeviceSettingsProto::decode(policy_data.policy_value()) else {
        return false;
    };
    get_device_block_dev_mode_policy_value(&payload)
}

/// Returns true if `DeviceBlockDevmode` is set to true in `device_policy`.
///
/// This is the C++ overload that takes a `ChromeDeviceSettingsProto`.
pub fn get_device_block_dev_mode_policy_value(device_policy: &ChromeDeviceSettingsProto) -> bool {
    if device_policy.has_system_settings() {
        let container = device_policy.system_settings();
        if container.has_block_devmode() {
            return container.block_devmode();
        }
    }
    false
}

/// Returns whether blocking developer mode by enterprise device policy is
/// allowed. The C++ reads the current process command line; here the caller
/// passes it.
///
/// If the switch `--disallow-policy-block-dev-mode` is set, this asks `image`
/// to crash on a non-test image, and returns false. Otherwise it returns true.
pub fn is_device_block_dev_mode_policy_allowed(
    command_line: &CommandLine,
    image: &dyn ChromeOsImage,
) -> bool {
    if command_line.has_switch(DISALLOW_POLICY_BLOCK_DEV_MODE) {
        image.crash_if_chromeos_non_test_image();
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::policy::proto::chrome_device_policy::SystemSettingsProto;
    use std::cell::Cell;

    struct FakeImage {
        crashed: Cell<bool>,
    }

    impl ChromeOsImage for FakeImage {
        fn crash_if_chromeos_non_test_image(&self) {
            self.crashed.set(true);
        }
    }

    fn settings_with_block_devmode(value: Option<bool>) -> ChromeDeviceSettingsProto {
        ChromeDeviceSettingsProto {
            system_settings: Some(SystemSettingsProto {
                block_devmode: value,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn device_policy_block_devmode_true() {
        let settings = settings_with_block_devmode(Some(true));
        assert!(get_device_block_dev_mode_policy_value(&settings));
    }

    #[test]
    fn device_policy_block_devmode_false_or_unset() {
        assert!(!get_device_block_dev_mode_policy_value(
            &settings_with_block_devmode(Some(false))
        ));
        assert!(!get_device_block_dev_mode_policy_value(
            &settings_with_block_devmode(None)
        ));
        assert!(!get_device_block_dev_mode_policy_value(
            &ChromeDeviceSettingsProto::default()
        ));
    }

    #[test]
    fn fetch_response_with_unparsable_policy_data_is_false() {
        let response = PolicyFetchResponse {
            policy_data: Some(vec![0xff, 0xff, 0xff]),
            ..Default::default()
        };
        assert!(!get_device_block_dev_mode_policy_value_from_fetch_response(
            &response
        ));
    }

    #[test]
    fn fetch_response_round_trip_block_devmode() {
        let payload = settings_with_block_devmode(Some(true));
        let policy_data = PolicyData {
            policy_value: Some(payload.encode()),
            ..Default::default()
        };
        let response = PolicyFetchResponse {
            policy_data: Some(policy_data.encode()),
            ..Default::default()
        };
        assert!(get_device_block_dev_mode_policy_value_from_fetch_response(
            &response
        ));
    }

    #[test]
    fn allowed_without_switch() {
        let image = FakeImage {
            crashed: Cell::new(false),
        };
        let command_line = CommandLine::from_argv(["chrome"]);
        assert!(is_device_block_dev_mode_policy_allowed(
            &command_line,
            &image
        ));
        assert!(!image.crashed.get());
    }

    #[test]
    fn disallowed_with_switch_asks_image_to_crash() {
        let image = FakeImage {
            crashed: Cell::new(false),
        };
        let switch = format!("--{DISALLOW_POLICY_BLOCK_DEV_MODE}");
        let command_line = CommandLine::from_argv(["chrome", switch.as_str()]);
        assert!(!is_device_block_dev_mode_policy_allowed(
            &command_line,
            &image
        ));
        assert!(image.crashed.get());
    }
}
