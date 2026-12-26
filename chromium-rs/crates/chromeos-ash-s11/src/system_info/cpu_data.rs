// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/system_info/cpu_data.h`.

/// `system_info::CpuData`: the final CPU usage and health numbers for the
/// System Info Provider.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CpuData {
    percent_usage_user: i32,
    percent_usage_system: i32,
    percent_usage_free: i32,
    average_cpu_temp_celsius: i32,
    scaling_current_frequency_khz: i32,
}

impl CpuData {
    pub fn set_percent_usage_user(&mut self, percent_usage_user: i32) {
        self.percent_usage_user = percent_usage_user;
    }

    pub fn set_percent_usage_system(&mut self, percent_usage_system: i32) {
        self.percent_usage_system = percent_usage_system;
    }

    pub fn set_percent_usage_free(&mut self, percent_usage_free: i32) {
        self.percent_usage_free = percent_usage_free;
    }

    pub fn set_average_cpu_temp_celsius(&mut self, average_cpu_temp_celsius: i32) {
        self.average_cpu_temp_celsius = average_cpu_temp_celsius;
    }

    pub fn set_scaling_average_current_frequency_khz(
        &mut self,
        scaling_current_frequency_khz: i32,
    ) {
        self.scaling_current_frequency_khz = scaling_current_frequency_khz;
    }

    pub fn get_percent_usage_user(&self) -> i32 {
        self.percent_usage_user
    }

    pub fn get_percent_usage_system(&self) -> i32 {
        self.percent_usage_system
    }

    pub fn get_percent_usage_free(&self) -> i32 {
        self.percent_usage_free
    }

    /// `GetPercentUsageTotalString()`: the decimal text of user plus system.
    /// The sum saturates at the `i32` limits.
    pub fn get_percent_usage_total_string(&self) -> String {
        self.percent_usage_user
            .saturating_add(self.percent_usage_system)
            .to_string()
    }

    pub fn get_average_cpu_temp_celsius(&self) -> i32 {
        self.average_cpu_temp_celsius
    }

    pub fn get_scaling_average_current_frequency_khz(&self) -> i32 {
        self.scaling_current_frequency_khz
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_string_is_user_plus_system() {
        let mut data = CpuData::default();
        data.set_percent_usage_user(30);
        data.set_percent_usage_system(12);
        data.set_percent_usage_free(58);
        data.set_average_cpu_temp_celsius(55);
        data.set_scaling_average_current_frequency_khz(2400);
        assert_eq!(data.get_percent_usage_total_string(), "42");
        assert_eq!(data.get_percent_usage_free(), 58);
        assert_eq!(data.get_average_cpu_temp_celsius(), 55);
        assert_eq!(data.get_scaling_average_current_frequency_khz(), 2400);
    }

    #[test]
    fn total_string_saturates() {
        let mut data = CpuData::default();
        data.set_percent_usage_user(i32::MAX);
        data.set_percent_usage_system(1);
        assert_eq!(data.get_percent_usage_total_string(), i32::MAX.to_string());
    }
}
