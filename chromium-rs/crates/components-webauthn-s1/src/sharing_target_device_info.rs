// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sharing_message/sharing_target_device_info.{h,cc}`.

use chromium_base::time::{Time, TimeDelta};
use components_sync_device_info_s1::device_info::FormFactor;
use components_webapps_s1::sharing_constants::SharingDevicePlatform;

/// `SharingTargetDeviceInfo`: a device that can receive a sharing message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharingTargetDeviceInfo {
    guid: String,
    client_name: String,
    platform: SharingDevicePlatform,
    pulse_interval: TimeDelta,
    form_factor: FormFactor,
    last_updated_timestamp: Time,
}

impl SharingTargetDeviceInfo {
    /// Makes the info of a device.
    pub fn new(
        guid: &str,
        client_name: &str,
        platform: SharingDevicePlatform,
        pulse_interval: TimeDelta,
        form_factor: FormFactor,
        last_updated_timestamp: Time,
    ) -> Self {
        Self {
            guid: guid.to_string(),
            client_name: client_name.to_string(),
            platform,
            pulse_interval,
            form_factor,
            last_updated_timestamp,
        }
    }

    /// Sync specific unique identifier for the device. A device that is wiped
    /// and set up again with sync gets a different ID. The same device might
    /// have more than one GUID if it has several accounts syncing.
    pub fn guid(&self) -> &str {
        &self.guid
    }

    /// The host name for the client.
    pub fn client_name(&self) -> &str {
        &self.client_name
    }

    /// The platform of the device.
    pub fn platform(&self) -> SharingDevicePlatform {
        self.platform
    }

    /// The pulse interval of the device.
    pub fn pulse_interval(&self) -> TimeDelta {
        self.pulse_interval
    }

    /// The form factor of the device.
    pub fn form_factor(&self) -> FormFactor {
        self.form_factor
    }

    /// The time at which this device was last updated.
    pub fn last_updated_timestamp(&self) -> Time {
        self.last_updated_timestamp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn getters_return_the_constructor_values() {
        let timestamp = Time::from_time_t(1_700_000_000);
        let info = SharingTargetDeviceInfo::new(
            "guid-1",
            "Client",
            SharingDevicePlatform::Linux,
            TimeDelta::from_minutes(5),
            FormFactor::Desktop,
            timestamp,
        );
        assert_eq!(info.guid(), "guid-1");
        assert_eq!(info.client_name(), "Client");
        assert_eq!(info.platform(), SharingDevicePlatform::Linux);
        assert_eq!(info.pulse_interval(), TimeDelta::from_minutes(5));
        assert_eq!(info.form_factor(), FormFactor::Desktop);
        assert_eq!(info.last_updated_timestamp(), timestamp);
        assert_eq!(info.clone(), info);
    }
}
