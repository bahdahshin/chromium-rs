// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `ash::system::StatisticsProvider` that the ported files use.
//!
//! This is not a port of a C++ file. `chromeos/ash/components/system/
//! statistics_provider.h` is in no crate. The C++ code reaches the provider
//! through a global `GetInstance()`. Here the caller passes it in as a
//! [`MachineStatistics`] value, which is the same lookup.

/// `StatisticsProvider::GetMachineStatistic(name)`.
pub trait MachineStatistics {
    /// The value of a machine statistic, or `None` when it is not set.
    fn get_machine_statistic(&self, name: &str) -> Option<&str>;
}

/// `system::kHardwareClassKey`, from `statistics_provider.h`.
pub const HARDWARE_CLASS_KEY: &str = "hardware_class";

/// `system::kActivateDateKey`, from `statistics_provider.h`.
pub const ACTIVATE_DATE_KEY: &str = "ActivateDate";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_names_of_statistics_provider_h() {
        assert_eq!(ACTIVATE_DATE_KEY, "ActivateDate");
        assert_eq!(HARDWARE_CLASS_KEY, "hardware_class");
    }
}
