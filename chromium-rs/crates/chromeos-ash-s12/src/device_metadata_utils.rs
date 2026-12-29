// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/utils/device_metadata_utils.{h,cc}`.
//!
//! `GetChromeMilestone()` and `GetFullHardwareClass()` read global state in C++.
//! Here the caller passes the version info and the machine statistics in, as
//! [`BaseVersionInfo`] and [`MachineStatistics`].

use chromium_proto::chromeos::ash::components::report::proto::fresnel_service::Channel as FresnelChannel;
use components_feature_engagement_s1::version_info_with_user_agent::BaseVersionInfo;
use components_variations_s2::channel::Channel as VersionChannel;

use crate::machine_statistics::{MachineStatistics, HARDWARE_CLASS_KEY};

/// The value of `GetFullHardwareClass()` when the statistic is missing.
const HARDWARE_CLASS_KEY_NOT_FOUND: &str = "HARDWARE_CLASS_KEY_NOT_FOUND";

/// `ash::report::utils::GetChromeChannel()`.
pub fn get_chrome_channel(channel: VersionChannel) -> FresnelChannel {
    match channel {
        VersionChannel::Canary => FresnelChannel::CHANNEL_CANARY,
        VersionChannel::Dev => FresnelChannel::CHANNEL_DEV,
        VersionChannel::Beta => FresnelChannel::CHANNEL_BETA,
        VersionChannel::Stable => FresnelChannel::CHANNEL_STABLE,
        VersionChannel::Unknown => FresnelChannel::CHANNEL_UNKNOWN,
    }
}

/// `ash::report::utils::GetChromeMilestone()`: the major version number.
pub fn get_chrome_milestone(version: &dyn BaseVersionInfo) -> String {
    version.major_version_number()
}

/// `ash::report::utils::GetFullHardwareClass()`. Returns the hardware class
/// statistic, or `HARDWARE_CLASS_KEY_NOT_FOUND` when it is not set. The log line
/// is not ported.
pub fn get_full_hardware_class(statistics: &dyn MachineStatistics) -> String {
    match statistics.get_machine_statistic(HARDWARE_CLASS_KEY) {
        Some(full_hardware_class) => full_hardware_class.to_owned(),
        None => HARDWARE_CLASS_KEY_NOT_FOUND.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// `system::FakeStatisticsProvider`: a map of statistics that can be set.
    #[derive(Default)]
    struct FakeStatistics(BTreeMap<String, String>);

    impl MachineStatistics for FakeStatistics {
        fn get_machine_statistic(&self, name: &str) -> Option<&str> {
            self.0.get(name).map(String::as_str)
        }
    }

    #[test]
    fn get_chrome_channel_maps_each_channel() {
        assert_eq!(
            get_chrome_channel(VersionChannel::Canary),
            FresnelChannel::CHANNEL_CANARY
        );
        assert_eq!(
            get_chrome_channel(VersionChannel::Dev),
            FresnelChannel::CHANNEL_DEV
        );
        assert_eq!(
            get_chrome_channel(VersionChannel::Beta),
            FresnelChannel::CHANNEL_BETA
        );
        assert_eq!(
            get_chrome_channel(VersionChannel::Stable),
            FresnelChannel::CHANNEL_STABLE
        );
        assert_eq!(
            get_chrome_channel(VersionChannel::Unknown),
            FresnelChannel::CHANNEL_UNKNOWN
        );
    }

    #[test]
    fn get_full_hardware_class_reads_the_statistic() {
        let mut statistics = FakeStatistics::default();
        assert_eq!(
            get_full_hardware_class(&statistics),
            "HARDWARE_CLASS_KEY_NOT_FOUND"
        );
        let real_hardware_class = "PHASER360 K6H-B44-I4F-B2E-R5M-R4B-A5I-A2A-Q3O";
        statistics.0.insert(
            HARDWARE_CLASS_KEY.to_owned(),
            real_hardware_class.to_owned(),
        );
        assert_eq!(get_full_hardware_class(&statistics), real_hardware_class);
    }

    #[test]
    fn get_full_hardware_class_keeps_an_empty_statistic() {
        // The C++ returns the statistic when it has a value, even an empty one.
        let mut statistics = FakeStatistics::default();
        statistics
            .0
            .insert(HARDWARE_CLASS_KEY.to_owned(), String::new());
        assert_eq!(get_full_hardware_class(&statistics), "");
    }
}
