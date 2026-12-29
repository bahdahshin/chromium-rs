// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/system_info/battery_health.h`.
//!
//! The C++ strings are `std::u16string`. They are `String` here, since the
//! values are display strings that the code builds itself.

/// `system_info::BatteryHealth`: the battery numbers that the System Info
/// Provider shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatteryHealth {
    cycle_count: i32,
    battery_wear_percentage: i32,
    power_time: String,
    accessibility_label: String,
    battery_percentage: i32,
}

impl BatteryHealth {
    pub fn set_cycle_count(&mut self, cycle_count: i32) {
        self.cycle_count = cycle_count;
    }

    pub fn set_battery_wear_percentage(&mut self, battery_wear_percentage: i32) {
        self.battery_wear_percentage = battery_wear_percentage;
    }

    pub fn set_power_time(&mut self, power_time: &str) {
        self.power_time = power_time.to_string();
    }

    pub fn set_accessibility_label(&mut self, accessibility_label: &str) {
        self.accessibility_label = accessibility_label.to_string();
    }

    pub fn set_battery_percentage(&mut self, battery_percentage: i32) {
        self.battery_percentage = battery_percentage;
    }

    pub fn get_cycle_count(&self) -> i32 {
        self.cycle_count
    }

    pub fn get_battery_wear_percentage(&self) -> i32 {
        self.battery_wear_percentage
    }

    pub fn get_power_time(&self) -> &str {
        &self.power_time
    }

    pub fn get_accessibility_label(&self) -> &str {
        &self.accessibility_label
    }

    pub fn get_battery_percentage(&self) -> i32 {
        self.battery_percentage
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_zero_and_empty() {
        let health = BatteryHealth::default();
        assert_eq!(health.get_cycle_count(), 0);
        assert_eq!(health.get_battery_wear_percentage(), 0);
        assert_eq!(health.get_power_time(), "");
        assert_eq!(health.get_accessibility_label(), "");
        assert_eq!(health.get_battery_percentage(), 0);
    }

    #[test]
    fn setters_store_values() {
        let mut health = BatteryHealth::default();
        health.set_cycle_count(42);
        health.set_battery_wear_percentage(7);
        health.set_power_time("2 hours");
        health.set_accessibility_label("Battery 50 percent");
        health.set_battery_percentage(50);
        assert_eq!(health.get_cycle_count(), 42);
        assert_eq!(health.get_battery_wear_percentage(), 7);
        assert_eq!(health.get_power_time(), "2 hours");
        assert_eq!(health.get_accessibility_label(), "Battery 50 percent");
        assert_eq!(health.get_battery_percentage(), 50);
    }
}
