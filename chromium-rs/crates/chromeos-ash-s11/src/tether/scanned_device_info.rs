// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/scanned_device_info.h` and `.cc`.

use chromium_proto::chromeos::ash::components::tether::proto::tether::DeviceStatus;
use chromium_proto::wire::Message;

/// `ash::tether::ScannedDeviceInfo`: a device that answered a scan.
#[derive(Clone, Debug)]
pub struct ScannedDeviceInfo {
    pub device_id: String,
    pub device_name: String,
    pub device_status: Option<DeviceStatus>,
    pub notifications_enabled: bool,
    pub setup_required: bool,
}

impl ScannedDeviceInfo {
    pub fn new(
        device_id: &str,
        device_name: &str,
        device_status: Option<DeviceStatus>,
        setup_required: bool,
        notifications_enabled: bool,
    ) -> Self {
        Self {
            device_id: device_id.to_string(),
            device_name: device_name.to_string(),
            device_status,
            notifications_enabled,
            setup_required,
        }
    }
}

/// The encoded form of a status. The C++ compares `SerializeAsString()`
/// results, so the status is compared the same way here.
fn serialize_status(status: &DeviceStatus) -> Vec<u8> {
    let mut bytes = Vec::new();
    status.encode_to(&mut bytes);
    bytes
}

impl PartialEq for ScannedDeviceInfo {
    /// `operator==`. The statuses are equal if both are absent, or if both are
    /// present and encode to the same bytes.
    fn eq(&self, other: &Self) -> bool {
        let statuses_equal = match (&self.device_status, &other.device_status) {
            (Some(first), Some(second)) => serialize_status(first) == serialize_status(second),
            (None, None) => true,
            _ => false,
        };
        statuses_equal
            && self.device_id == other.device_id
            && self.notifications_enabled == other.notifications_enabled
            && self.device_name == other.device_name
            && self.setup_required == other.setup_required
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(status: Option<DeviceStatus>) -> ScannedDeviceInfo {
        ScannedDeviceInfo::new("device", "Pixel", status, false, true)
    }

    #[test]
    fn equal_when_all_fields_are_equal() {
        assert_eq!(info(None), info(None));
        let status = DeviceStatus {
            battery_percentage: Some(70),
            ..Default::default()
        };
        assert_eq!(info(Some(status.clone())), info(Some(status)));
    }

    #[test]
    fn a_status_on_only_one_side_is_not_equal() {
        let status = DeviceStatus {
            battery_percentage: Some(70),
            ..Default::default()
        };
        assert_ne!(info(Some(status.clone())), info(None));
        assert_ne!(info(None), info(Some(status)));
    }

    #[test]
    fn different_statuses_are_not_equal() {
        let first = DeviceStatus {
            battery_percentage: Some(70),
            ..Default::default()
        };
        let second = DeviceStatus {
            battery_percentage: Some(71),
            ..Default::default()
        };
        assert_ne!(info(Some(first)), info(Some(second)));
    }

    #[test]
    fn other_fields_are_compared() {
        let mut other = info(None);
        other.setup_required = true;
        assert_ne!(info(None), other);

        let mut renamed = info(None);
        renamed.device_name = "Other".to_string();
        assert_ne!(info(None), renamed);

        let mut muted = info(None);
        muted.notifications_enabled = false;
        assert_ne!(info(None), muted);

        let mut other_id = info(None);
        other_id.device_id = "other".to_string();
        assert_ne!(info(None), other_id);
    }
}
