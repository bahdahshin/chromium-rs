// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/device_status_util.h` and `.cc`.
//!
//! The C++ function has three output pointers, and each may be null. Here the
//! function returns all three values, so a caller that does not need one just
//! ignores it.

use chromium_proto::chromeos::ash::components::tether::proto::tether::DeviceStatus;

/// The carrier name that the settings UI replaces with a localized string.
pub const DEFAULT_CELL_CARRIER_NAME: &str = "unknown-carrier";

/// The values of a [`DeviceStatus`] that the settings UI shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NormalizedDeviceStatus {
    /// The carrier, or [`DEFAULT_CELL_CARRIER_NAME`] if there is none.
    pub carrier: String,
    /// The battery percentage, between 0 and 100. 100 if it is not known.
    pub battery_percentage: i32,
    /// The signal strength, between 0 and 100. 100 if it is not known.
    pub signal_strength: i32,
}

/// `NormalizeDeviceStatus()`.
pub fn normalize_device_status(status: &DeviceStatus) -> NormalizedDeviceStatus {
    // Use a sentinel value if carrier information is not available. This value
    // is special-cased and replaced with a localized string in the settings UI.
    let carrier = match status.cell_provider.as_deref() {
        Some(provider) if !provider.is_empty() => provider.to_string(),
        _ => DEFAULT_CELL_CARRIER_NAME.to_string(),
    };

    // If battery or signal strength are missing, assume they are 100. For
    // battery percentage, force the value to be between 0 and 100.
    let battery_percentage = status
        .battery_percentage
        .map_or(100, |percentage| percentage.clamp(0, 100));

    // Android signal strength is measured between 0 and 4 (inclusive), but
    // Chrome OS signal strength is measured between 0 and 100 (inclusive). The
    // conversion factor is 100 / 4. The product saturates, where the C++ would
    // overflow.
    const CONVERSION_FACTOR: i32 = 100 / 4;
    let signal_strength = status.connection_strength.map_or(100, |strength| {
        CONVERSION_FACTOR.saturating_mul(strength).clamp(0, 100)
    });

    NormalizedDeviceStatus {
        carrier,
        battery_percentage,
        signal_strength,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // device_status_util_unittest.cc: DeviceStatusUtilTest. The C++ helper
    // CreateTestDeviceStatus() sets a field only when it is not
    // kDoNotSet*Field, so an absent value here is an unset field.
    fn create_test_device_status(
        cell_provider_name: Option<&str>,
        battery_percentage: Option<i32>,
        connection_strength: Option<i32>,
    ) -> DeviceStatus {
        DeviceStatus {
            cell_provider: cell_provider_name.map(str::to_string),
            battery_percentage,
            connection_strength,
            ..Default::default()
        }
    }

    #[test]
    fn test_not_present() {
        let status = create_test_device_status(None, None, None);
        let normalized = normalize_device_status(&status);
        assert_eq!("unknown-carrier", normalized.carrier);
        assert_eq!(100, normalized.battery_percentage);
        assert_eq!(100, normalized.signal_strength);
    }

    #[test]
    fn test_empty_cell_provider() {
        let status = create_test_device_status(Some(""), None, None);
        let normalized = normalize_device_status(&status);
        assert_eq!("unknown-carrier", normalized.carrier);
        assert_eq!(100, normalized.battery_percentage);
        assert_eq!(100, normalized.signal_strength);
    }

    #[test]
    fn test_below_min_value() {
        let status = create_test_device_status(Some("cellProvider"), Some(-1), Some(-1));
        let normalized = normalize_device_status(&status);
        assert_eq!("cellProvider", normalized.carrier);
        assert_eq!(0, normalized.battery_percentage);
        assert_eq!(0, normalized.signal_strength);
    }

    #[test]
    fn test_above_max_value() {
        let status = create_test_device_status(Some("cellProvider"), Some(101), Some(5));
        let normalized = normalize_device_status(&status);
        assert_eq!("cellProvider", normalized.carrier);
        assert_eq!(100, normalized.battery_percentage);
        assert_eq!(100, normalized.signal_strength);
    }

    #[test]
    fn test_valid_values() {
        let status = create_test_device_status(Some("cellProvider"), Some(50), Some(2));
        let normalized = normalize_device_status(&status);
        assert_eq!("cellProvider", normalized.carrier);
        assert_eq!(50, normalized.battery_percentage);
        assert_eq!(50, normalized.signal_strength);
    }
}
