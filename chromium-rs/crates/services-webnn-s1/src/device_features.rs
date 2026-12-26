// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/device_features.h` and `.cc`, for Linux
//! and ChromeOS. The Windows, Android, Apple and Blink-only features are not
//! ported.
//!
//! The C++ reads the global `base::FeatureList`. Here the state is passed in.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureList};
use chromium_mojom::services::device::public::mojom::geolocation_internals::LocationProviderManagerMode;

pub static GENERIC_SENSOR_EXTRA_CLASSES: Feature = Feature {
    name: "GenericSensorExtraClasses",
    enabled_by_default: false,
};

pub static SENSORS_ALLOW_ASK_BLOCK_PERMISSION_MODEL: Feature = Feature {
    name: "SensorsAllowAskBlockPermissionModel",
    enabled_by_default: false,
};

pub static SENSORS_ASK_BY_DEFAULT: Feature = Feature {
    name: "SensorsAskByDefault",
    enabled_by_default: false,
};

pub static SENSOR_PRIVACY_MITIGATIONS: Feature = Feature {
    name: "SensorPrivacyMitigations",
    enabled_by_default: true,
};

pub static SENSORS_OVER_MOJO: Feature = Feature {
    name: "SensorsOverMojo",
    enabled_by_default: true,
};

pub static SERIAL_PORT_CONNECTED: Feature = Feature {
    name: "SerialPortConnected",
    enabled_by_default: true,
};

pub static WEB_SERIAL_WORLD_ISOLATED_CACHE: Feature = Feature {
    name: "WebSerialWorldIsolatedCache",
    enabled_by_default: true,
};

pub static AVOID_BLUETOOTH_PROMPT_IN_GET_PORTS: Feature = Feature {
    name: "AvoidBluetoothPromptInGetPorts",
    enabled_by_default: true,
};

pub static WEB_USB_BLOCKLIST: Feature = Feature {
    name: "WebUSBBlocklist",
    enabled_by_default: true,
};

pub static WEB_USB_PROTECTED_CLASS_CONTROL_TRANSFER_BLOCK: Feature = Feature {
    name: "WebUsbProtectedClassControlTransferBlock",
    enabled_by_default: true,
};

pub static WEB_USB_HARDEN_ENDPOINT_ALIASING: Feature = Feature {
    name: "WebUsbHardenEndpointAliasing",
    enabled_by_default: true,
};

pub static WEB_USB_CLEAR_CLAIMS_ON_SET_CONFIGURATION: Feature = Feature {
    name: "WebUsbClearClaimsOnSetConfiguration",
    enabled_by_default: true,
};

pub static WEB_USB_ENFORCE_STANDARD_REQUEST_ALLOWLIST: Feature = Feature {
    name: "WebUsbEnforceStandardRequestAllowlist",
    enabled_by_default: true,
};

pub static WEB_HID_ATTRIBUTE_ALLOWS_BACK_FORWARD_CACHE: Feature = Feature {
    name: "WebHidAttributeAllowsBackForwardCache",
    enabled_by_default: true,
};

/// `kLocationProviderManager`. Enabled on Mac and Windows, disabled elsewhere.
/// The Linux and ChromeOS port uses the disabled default.
pub static LOCATION_PROVIDER_MANAGER: Feature = Feature {
    name: "LocationProviderManager",
    enabled_by_default: false,
};

pub static SECURITY_KEY_HID_INTERFACES_ARE_FIDO: Feature = Feature {
    name: "SecurityKeyHidInterfacesAreFido",
    enabled_by_default: true,
};

pub static WEB_HID_RECURSIVE_FILTERING: Feature = Feature {
    name: "WebHidRecursiveFiltering",
    enabled_by_default: true,
};

pub static HID_VALIDATE_FEATURE_REPORT_SIZE: Feature = Feature {
    name: "HidValidateFeatureReportSize",
    enabled_by_default: true,
};

const LOCATION_PROVIDER_MANAGER_MODE_OPTIONS: &[(&str, LocationProviderManagerMode)] = &[
    ("NetworkOnly", LocationProviderManagerMode::kNetworkOnly),
    ("PlatformOnly", LocationProviderManagerMode::kPlatformOnly),
    (
        "HybridPlatform",
        LocationProviderManagerMode::kHybridPlatform,
    ),
    (
        "HybridPlatform2",
        LocationProviderManagerMode::kHybridPlatform2,
    ),
];

/// `kLocationProviderManagerParam`. Its default on Linux is `kNetworkOnly`.
pub static LOCATION_PROVIDER_MANAGER_PARAM: EnumFeatureParam<LocationProviderManagerMode> =
    EnumFeatureParam {
        feature: &LOCATION_PROVIDER_MANAGER,
        name: "LocationProviderManagerMode",
        default: LocationProviderManagerMode::kNetworkOnly,
        options: LOCATION_PROVIDER_MANAGER_MODE_OPTIONS,
    };

/// `IsOsLevelGeolocationPermissionSupportEnabled()` for Linux and ChromeOS.
/// `OS_LEVEL_GEOLOCATION_PERMISSION_SUPPORTED` is not set in this port, so the
/// answer is `false`.
pub fn is_os_level_geolocation_permission_support_enabled() -> bool {
    false
}

/// `GetLocationProviderManagerMode()` for Linux.
///
/// `should_prefer_location_portal` is the result of the C++
/// `ShouldPreferLocationPortal()`, which is `base::nix::GetAppSandbox() !=
/// AppSandbox::kNone` when D-Bus is in use. The caller supplies it, because the
/// sandbox check is an operating system query.
pub fn get_location_provider_manager_mode(
    features: &FeatureList,
    should_prefer_location_portal: bool,
) -> LocationProviderManagerMode {
    if features.is_enabled(&LOCATION_PROVIDER_MANAGER)
        && features
            .param(
                &LOCATION_PROVIDER_MANAGER,
                LOCATION_PROVIDER_MANAGER_PARAM.name,
            )
            .unwrap_or("")
            .is_empty()
    {
        return if should_prefer_location_portal {
            LocationProviderManagerMode::kHybridPlatform2
        } else {
            LocationProviderManagerMode::kNetworkOnly
        };
    }
    LOCATION_PROVIDER_MANAGER_PARAM.get(features)
}

/// `kAutomaticUsbDetach`. Disabled by default on Linux.
pub static AUTOMATIC_USB_DETACH: Feature = Feature {
    name: "AutomaticUsbDetach",
    enabled_by_default: false,
};

/// `kProductNameOverHidName`. Linux and ChromeOS.
pub static PRODUCT_NAME_OVER_HID_NAME: Feature = Feature {
    name: "ProductNameOverHidName",
    enabled_by_default: true,
};

/// `kWakeLockInhibitPortal`. Linux.
pub static WAKE_LOCK_INHIBIT_PORTAL: Feature = Feature {
    name: "WakeLockInhibitPortal",
    enabled_by_default: true,
};

/// `kSerialSplitDtrAndRts`. Every platform except Windows.
pub static SERIAL_SPLIT_DTR_AND_RTS: Feature = Feature {
    name: "SerialSplitDtrAndRts",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_mode_defaults_without_feature() {
        let features = FeatureList::default();
        assert_eq!(
            get_location_provider_manager_mode(&features, true),
            LocationProviderManagerMode::kNetworkOnly
        );
    }

    #[test]
    fn location_mode_portal_when_enabled_without_param() {
        let mut features = FeatureList::default();
        features.set_enabled(&LOCATION_PROVIDER_MANAGER, true);
        assert_eq!(
            get_location_provider_manager_mode(&features, true),
            LocationProviderManagerMode::kHybridPlatform2
        );
        assert_eq!(
            get_location_provider_manager_mode(&features, false),
            LocationProviderManagerMode::kNetworkOnly
        );
        features.set_param(
            &LOCATION_PROVIDER_MANAGER,
            "LocationProviderManagerMode",
            "PlatformOnly",
        );
        assert_eq!(
            get_location_provider_manager_mode(&features, true),
            LocationProviderManagerMode::kPlatformOnly
        );
    }

    #[test]
    fn os_level_geolocation_is_off() {
        assert!(!is_os_level_geolocation_permission_support_enabled());
    }
}
