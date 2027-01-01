// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/configuration_keys.h` and `.cc`: the keys
//! of the OOBE configuration, and the checks on them.

use chromium_base::value::{Dict, Value};

/// `configuration::kWelcomeNext`.
pub const WELCOME_NEXT: &str = "welcomeNext";
/// `configuration::kInputMethod`.
pub const INPUT_METHOD: &str = "inputMethod";
/// `configuration::kLanguage`.
pub const LANGUAGE: &str = "language";
/// `configuration::kEnableDemoMode`.
pub const ENABLE_DEMO_MODE: &str = "enableDemoMode";
/// `configuration::kDemoModePreferencesNext`.
pub const DEMO_MODE_PREFERENCES_NEXT: &str = "demoPreferencesNext";
/// `configuration::kNetworkSelectGUID`.
pub const NETWORK_SELECT_GUID: &str = "networkSelectGuid";
/// `configuration::kNetworkOfflineDemo`.
pub const NETWORK_OFFLINE_DEMO: &str = "networkOfflineDemo";
/// `configuration::kNetworkUseConnected`.
pub const NETWORK_USE_CONNECTED: &str = "networkUseConnected";
/// `configuration::kNetworkConfig`.
pub const NETWORK_CONFIG: &str = "networkConfig";
/// `configuration::kDeviceRequisition`.
pub const DEVICE_REQUISITION: &str = "deviceRequisition";
/// `configuration::kEULASendUsageStatistics`.
pub const EULA_SEND_USAGE_STATISTICS: &str = "eulaSendStatistics";
/// `configuration::kEULAAutoAccept`.
pub const EULA_AUTO_ACCEPT: &str = "eulaAutoAccept";
/// `configuration::kArcTosAutoAccept`.
pub const ARC_TOS_AUTO_ACCEPT: &str = "arcTosAutoAccept";
/// `configuration::kRestoreAfterRollback`.
pub const RESTORE_AFTER_ROLLBACK: &str = "enrollmentRestoreAfterRollback";
/// `configuration::kEnrollmentAssetId`.
pub const ENROLLMENT_ASSET_ID: &str = "enrollmentAssetId";
/// `configuration::kEnrollmentLocation`.
pub const ENROLLMENT_LOCATION: &str = "enrollmentLocation";
/// `configuration::kEnrollmentAutoAttributes`.
pub const ENROLLMENT_AUTO_ATTRIBUTES: &str = "enrollmentAutoAttributes";
/// `configuration::kEnrollmentToken`.
pub const ENROLLMENT_TOKEN: &str = "enrollmentToken";
/// `configuration::kSkipEnrollmentSuccessScreen`.
pub const SKIP_ENROLLMENT_SUCCESS_SCREEN: &str = "skipEnrollmentSuccessScreen";
/// `configuration::kSkipUpdateOptOutScreen`.
pub const SKIP_UPDATE_OPT_OUT_SCREEN: &str = "skipUpdateOptOutScreen";
/// `configuration::kSkipHIDScreen`.
pub const SKIP_HID_SCREEN: &str = "skipHidScreen";
/// `configuration::kSource`.
pub const SOURCE: &str = "source";

/// `configuration::ConfigurationHandlerSide`: which code handles a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ConfigurationHandlerSide {
    /// Handled by JS code.
    HandlerJs,
    /// Handled by C++ code.
    HandlerCpp,
    /// Used in both JS and C++ code.
    HandlerBoth,
    /// Not used by code, for documentation only.
    HandlerDoc,
}

/// The type of a configuration value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ValueType {
    Boolean,
    String,
}

impl ValueType {
    fn matches(self, value: &Value) -> bool {
        match self {
            Self::Boolean => matches!(value, Value::Bool(_)),
            Self::String => matches!(value, Value::String(_)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct ConfigurationKey {
    key: &'static str,
    value_type: ValueType,
    side: ConfigurationHandlerSide,
}

/// `kAllConfigurationKeys`, in the same order. `ENROLLMENT_LOCATION` is listed
/// twice, with two types, as in the C++.
const ALL_CONFIGURATION_KEYS: &[ConfigurationKey] = &[
    ConfigurationKey {
        key: WELCOME_NEXT,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerJs,
    },
    ConfigurationKey {
        key: LANGUAGE,
        value_type: ValueType::String,
        side: ConfigurationHandlerSide::HandlerJs,
    },
    ConfigurationKey {
        key: INPUT_METHOD,
        value_type: ValueType::String,
        side: ConfigurationHandlerSide::HandlerJs,
    },
    ConfigurationKey {
        key: NETWORK_SELECT_GUID,
        value_type: ValueType::String,
        side: ConfigurationHandlerSide::HandlerJs,
    },
    ConfigurationKey {
        key: NETWORK_USE_CONNECTED,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerJs,
    },
    ConfigurationKey {
        key: NETWORK_CONFIG,
        value_type: ValueType::String,
        side: ConfigurationHandlerSide::HandlerCpp,
    },
    ConfigurationKey {
        key: EULA_SEND_USAGE_STATISTICS,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerJs,
    },
    ConfigurationKey {
        key: EULA_AUTO_ACCEPT,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerJs,
    },
    ConfigurationKey {
        key: RESTORE_AFTER_ROLLBACK,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerCpp,
    },
    ConfigurationKey {
        key: DEVICE_REQUISITION,
        value_type: ValueType::String,
        side: ConfigurationHandlerSide::HandlerCpp,
    },
    ConfigurationKey {
        key: ENROLLMENT_LOCATION,
        value_type: ValueType::String,
        side: ConfigurationHandlerSide::HandlerCpp,
    },
    ConfigurationKey {
        key: ENROLLMENT_LOCATION,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerCpp,
    },
    ConfigurationKey {
        key: ENABLE_DEMO_MODE,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerBoth,
    },
    ConfigurationKey {
        key: DEMO_MODE_PREFERENCES_NEXT,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerJs,
    },
    ConfigurationKey {
        key: NETWORK_OFFLINE_DEMO,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerJs,
    },
    ConfigurationKey {
        key: ARC_TOS_AUTO_ACCEPT,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerBoth,
    },
    ConfigurationKey {
        key: ENROLLMENT_TOKEN,
        value_type: ValueType::String,
        side: ConfigurationHandlerSide::HandlerCpp,
    },
    ConfigurationKey {
        key: SKIP_ENROLLMENT_SUCCESS_SCREEN,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerCpp,
    },
    ConfigurationKey {
        key: SKIP_UPDATE_OPT_OUT_SCREEN,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerCpp,
    },
    ConfigurationKey {
        key: SKIP_HID_SCREEN,
        value_type: ValueType::Boolean,
        side: ConfigurationHandlerSide::HandlerCpp,
    },
    ConfigurationKey {
        key: SOURCE,
        value_type: ValueType::String,
        side: ConfigurationHandlerSide::HandlerCpp,
    },
    ConfigurationKey {
        key: "desc",
        value_type: ValueType::String,
        side: ConfigurationHandlerSide::HandlerDoc,
    },
    ConfigurationKey {
        key: "testValue",
        value_type: ValueType::String,
        side: ConfigurationHandlerSide::HandlerBoth,
    },
];

/// `ValidateConfiguration()`: whether every known key has the right type.
/// Unknown keys are allowed.
pub fn validate_configuration(configuration: &Dict) -> bool {
    let mut clone = configuration.clone();
    let mut valid = true;
    for key in ALL_CONFIGURATION_KEYS {
        if let Some(value) = clone.get(key.key) {
            if !key.value_type.matches(value) {
                valid = false;
            }
            clone.remove(key.key);
        }
    }
    valid
}

/// `FilterConfiguration()`: the keys of `configuration` that `side` handles.
///
/// # Panics
///
/// Panics unless `side` is `HandlerCpp` or `HandlerJs`, as the C++ CHECK does.
pub fn filter_configuration(configuration: &Dict, side: ConfigurationHandlerSide) -> Dict {
    assert!(
        side == ConfigurationHandlerSide::HandlerCpp || side == ConfigurationHandlerSide::HandlerJs
    );
    let mut filtered = Dict::new();
    for key in ALL_CONFIGURATION_KEYS {
        if key.side == side || key.side == ConfigurationHandlerSide::HandlerBoth {
            if let Some(value) = configuration.get(key.key) {
                filtered.insert(key.key.to_string(), value.clone());
            }
        }
    }
    filtered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(entries: &[(&str, Value)]) -> Dict {
        entries
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn validate_accepts_known_keys_with_right_types() {
        let config = dict(&[
            (WELCOME_NEXT, Value::Bool(true)),
            (LANGUAGE, Value::String("en-US".to_string())),
            ("unknown_key", Value::Int(3)),
        ]);
        assert!(validate_configuration(&config));
    }

    #[test]
    fn validate_rejects_wrong_type() {
        let config = dict(&[(WELCOME_NEXT, Value::String("yes".to_string()))]);
        assert!(!validate_configuration(&config));
    }

    #[test]
    fn filter_keeps_keys_of_the_side_and_both() {
        let config = dict(&[
            (LANGUAGE, Value::String("en".to_string())),
            (ENABLE_DEMO_MODE, Value::Bool(false)),
            (SOURCE, Value::String("PACKAGING_TOOL".to_string())),
        ]);
        let js = filter_configuration(&config, ConfigurationHandlerSide::HandlerJs);
        assert_eq!(js.len(), 2);
        assert!(js.contains_key(LANGUAGE));
        assert!(js.contains_key(ENABLE_DEMO_MODE));
        let cpp = filter_configuration(&config, ConfigurationHandlerSide::HandlerCpp);
        assert!(cpp.contains_key(SOURCE));
        assert!(cpp.contains_key(ENABLE_DEMO_MODE));
        assert!(!cpp.contains_key(LANGUAGE));
    }

    #[test]
    #[should_panic]
    fn filter_rejects_both_and_doc_sides() {
        let _ = filter_configuration(&Dict::new(), ConfigurationHandlerSide::HandlerBoth);
    }
}
