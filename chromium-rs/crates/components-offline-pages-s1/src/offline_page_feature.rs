// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/offline_page_feature.h` and `.cc`.
//!
//! The C++ reads the command line and the feature list of the process. Here
//! both are passed in.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList};

/// `kOfflinePagesInDownloadHomeOpenInCctFeature`.
pub const OFFLINE_PAGES_IN_DOWNLOAD_HOME_OPEN_IN_CCT_FEATURE: Feature = Feature {
    name: "OfflinePagesInDownloadHomeOpenInCct",
    enabled_by_default: true,
};

/// `kPrefetchingOfflinePagesExperimentsOption`.
pub const PREFETCHING_OFFLINE_PAGES_EXPERIMENTS_OPTION: &str = "exp";

/// The switch that shortens the snapshot delay for tests.
const OFFLINE_PAGES_USE_TESTING_SNAPSHOT_DELAY: &str = "short-offline-page-snapshot-delay-for-test";

/// `ShouldUseTestingSnapshotDelay()`.
pub fn should_use_testing_snapshot_delay(command_line: &CommandLine) -> bool {
    command_line.has_switch(OFFLINE_PAGES_USE_TESTING_SNAPSHOT_DELAY)
}

/// `ShouldOfflinePagesInDownloadHomeOpenInCct()`.
pub fn should_offline_pages_in_download_home_open_in_cct(features: &FeatureList) -> bool {
    features.is_enabled(&OFFLINE_PAGES_IN_DOWNLOAD_HOME_OPEN_IN_CCT_FEATURE)
}

/// `IsOnTheFlyMhtmlHashComputationEnabled()`: always false.
pub fn is_on_the_fly_mhtml_hash_computation_enabled() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cct_feature_is_enabled_by_default() {
        let mut features = FeatureList::default();
        assert!(should_offline_pages_in_download_home_open_in_cct(&features));
        features.set_enabled(&OFFLINE_PAGES_IN_DOWNLOAD_HOME_OPEN_IN_CCT_FEATURE, false);
        assert!(!should_offline_pages_in_download_home_open_in_cct(
            &features
        ));
    }

    #[test]
    fn testing_snapshot_delay_follows_the_switch() {
        let plain = CommandLine::from_argv(["chrome"]);
        assert!(!should_use_testing_snapshot_delay(&plain));
        let switched =
            CommandLine::from_argv(["chrome", "--short-offline-page-snapshot-delay-for-test"]);
        assert!(should_use_testing_snapshot_delay(&switched));
    }

    #[test]
    fn mhtml_hash_computation_is_disabled() {
        assert!(!is_on_the_fly_mhtml_hash_computation_enabled());
    }
}
