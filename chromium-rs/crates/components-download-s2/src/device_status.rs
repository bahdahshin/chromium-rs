// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/internal/background_service/scheduler/
//! device_status.h` and `device_status.cc`.

use components_download_s1::download_params::{
    BatteryRequirements, NetworkRequirements, SchedulingParams,
};

/// `download::BatteryStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BatteryStatus {
    Charging = 0,
    NotCharging = 1,
    Unknown = 2,
}

/// `download::NetworkStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum NetworkStatus {
    Disconnected = 0,
    /// WIFI or Ethernet.
    Unmetered = 1,
    /// Mobile networks.
    Metered = 2,
}

/// `DeviceStatus::Result`: which requirements the device meets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceStatusResult {
    pub meets_battery_requirement: bool,
    pub meets_network_requirement: bool,
}

impl DeviceStatusResult {
    pub fn meets_requirements(&self) -> bool {
        self.meets_battery_requirement && self.meets_network_requirement
    }
}

/// `download::DeviceStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceStatus {
    pub battery_status: BatteryStatus,
    /// Battery percentage which is in the range of [0, 100].
    pub battery_percentage: i32,
    pub network_status: NetworkStatus,
}

impl DeviceStatus {
    /// Optimal battery percentage that always starts the background task.
    pub const BATTERY_PERCENTAGE_ALWAYS_START: i32 = 0;

    /// `DeviceStatus(BatteryStatus, NetworkStatus)`: the battery percentage is 0.
    pub fn new(battery: BatteryStatus, network: NetworkStatus) -> Self {
        Self::with_battery_percentage(battery, 0, network)
    }

    /// `DeviceStatus(BatteryStatus, int, NetworkStatus)`.
    pub fn with_battery_percentage(
        battery: BatteryStatus,
        battery_percentage: i32,
        network: NetworkStatus,
    ) -> Self {
        Self {
            battery_status: battery,
            battery_percentage,
            network_status: network,
        }
    }

    /// Returns which conditions of the scheduling parameters the current device
    /// status meets.
    pub fn meets_condition(
        &self,
        params: &SchedulingParams,
        download_battery_percentage: i32,
    ) -> DeviceStatusResult {
        debug_assert!(download_battery_percentage <= 100);
        let meets_battery_requirement = match params.battery_requirements {
            BatteryRequirements::BatteryInsensitive => {
                // Any battery level.
                true
            }
            BatteryRequirements::BatterySensitive => {
                // Device is charging or in high battery percentage.
                self.battery_status == BatteryStatus::Charging
                    || self.battery_percentage >= download_battery_percentage
            }
            BatteryRequirements::BatteryCharging => {
                // Device must be charging.
                self.battery_status == BatteryStatus::Charging
            }
        };
        let meets_network_requirement = match params.network_requirements {
            NetworkRequirements::None => self.network_status != NetworkStatus::Disconnected,
            NetworkRequirements::Optimistic | NetworkRequirements::Unmetered => {
                self.network_status == NetworkStatus::Unmetered
            }
        };
        DeviceStatusResult {
            meets_battery_requirement,
            meets_network_requirement,
        }
    }
}

impl Default for DeviceStatus {
    fn default() -> Self {
        Self::with_battery_percentage(BatteryStatus::NotCharging, 0, NetworkStatus::Disconnected)
    }
}

/// `download::Criteria`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Criteria {
    pub requires_battery_charging: bool,
    pub requires_unmetered_network: bool,
    pub optimal_battery_percentage: i32,
}

impl Criteria {
    /// `Criteria(int)`: requires charging and an unmetered network.
    pub fn new(optimal_battery_percentage: i32) -> Self {
        Self::with_requirements(true, true, optimal_battery_percentage)
    }

    /// `Criteria(bool, bool, int)`.
    pub fn with_requirements(
        requires_battery_charging: bool,
        requires_unmetered_network: bool,
        optimal_battery_percentage: i32,
    ) -> Self {
        Self {
            requires_battery_charging,
            requires_unmetered_network,
            optimal_battery_percentage,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(battery: BatteryRequirements, network: NetworkRequirements) -> SchedulingParams {
        SchedulingParams {
            battery_requirements: battery,
            network_requirements: network,
            ..SchedulingParams::default()
        }
    }

    #[test]
    fn default_status_is_not_charging_and_disconnected() {
        let status = DeviceStatus::default();
        assert_eq!(status.battery_status, BatteryStatus::NotCharging);
        assert_eq!(status.battery_percentage, 0);
        assert_eq!(status.network_status, NetworkStatus::Disconnected);
    }

    #[test]
    fn insensitive_battery_and_connected_network_meet_conditions() {
        let status = DeviceStatus::new(BatteryStatus::NotCharging, NetworkStatus::Metered);
        let result = status.meets_condition(
            &params(
                BatteryRequirements::BatteryInsensitive,
                NetworkRequirements::None,
            ),
            50,
        );
        assert!(result.meets_battery_requirement);
        assert!(result.meets_network_requirement);
        assert!(result.meets_requirements());
    }

    #[test]
    fn sensitive_battery_uses_percentage_or_charging() {
        let low = DeviceStatus::with_battery_percentage(
            BatteryStatus::NotCharging,
            30,
            NetworkStatus::Unmetered,
        );
        let p = params(
            BatteryRequirements::BatterySensitive,
            NetworkRequirements::Unmetered,
        );
        assert!(!low.meets_condition(&p, 50).meets_battery_requirement);
        assert!(low.meets_condition(&p, 30).meets_battery_requirement);

        let charging = DeviceStatus::new(BatteryStatus::Charging, NetworkStatus::Unmetered);
        assert!(charging.meets_condition(&p, 100).meets_battery_requirement);
    }

    #[test]
    fn charging_required_and_optimistic_network() {
        let status = DeviceStatus::with_battery_percentage(
            BatteryStatus::NotCharging,
            100,
            NetworkStatus::Metered,
        );
        let result = status.meets_condition(
            &params(
                BatteryRequirements::BatteryCharging,
                NetworkRequirements::Optimistic,
            ),
            0,
        );
        assert!(!result.meets_battery_requirement);
        assert!(!result.meets_network_requirement);
        assert!(!result.meets_requirements());
    }

    #[test]
    fn criteria_constructors_set_fields() {
        assert_eq!(
            Criteria::new(20),
            Criteria {
                requires_battery_charging: true,
                requires_unmetered_network: true,
                optimal_battery_percentage: 20,
            }
        );
        assert_eq!(
            Criteria::with_requirements(false, true, 5),
            Criteria {
                requires_battery_charging: false,
                requires_unmetered_network: true,
                optimal_battery_percentage: 5,
            }
        );
    }
}
