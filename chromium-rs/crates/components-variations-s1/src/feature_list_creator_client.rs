// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/feature_list_creator/feature_list_creator_client.{h,cc}`.
//!
//! The `FlagsState`, `FlagsStorage` and `MetricsServicesManager` accessors are
//! not here: their types are not in the crates. The embedder supplies them.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList};

use crate::crash_keys::{is_default_boring_switch, SwitchFilterFunction};
use crate::platform_field_trials::PlatformFieldTrials;

/// Supplies embedder-specific objects and hooks to the feature list creation.
pub trait FeatureListCreatorClient {
    /// `flags_ui::FlagsState`, which the embedder supplies.
    type FlagsState;
    /// `flags_ui::FlagsStorage`, which the embedder supplies.
    type FlagsStorage;
    /// `MetricsServicesManager`, which the embedder supplies.
    type MetricsServicesManager;

    /// Returns the `FlagsState` for `about:flags` entries.
    fn get_flags_state(&mut self) -> &mut Self::FlagsState;

    /// Creates the `FlagsStorage` that reads the active `about:flags` entries. The
    /// Local State exists when this is called.
    fn create_flags_storage(&mut self) -> Box<Self::FlagsStorage>;

    /// Returns the `MetricsServicesManager`, creating it if needed. The embedder
    /// keeps ownership, and it must outlive the feature list creation.
    fn get_or_create_metrics_services_manager(&mut self) -> &mut Self::MetricsServicesManager;

    /// Returns the switch filter for `crash_keys::set_switches_from_command_line`.
    /// It is `is_default_boring_switch` by default.
    fn get_switch_filter(&self) -> SwitchFilterFunction {
        is_default_boring_switch
    }

    /// Runs after the `about:flags` parameter registration and before the field
    /// trial setup. The embedder can change `feature_list` here.
    fn will_set_up_field_trials(&mut self, _feature_list: &mut FeatureList) {}

    /// Returns the `PlatformFieldTrials` for the field trial setup.
    fn get_platform_field_trials(&mut self) -> &mut dyn PlatformFieldTrials;

    /// Computes extra feature overrides from `command_line`, after the
    /// `about:flags` switch conversion. Each override is a feature and whether it
    /// is enabled. They apply after `--enable-features` and `--disable-features`,
    /// and before the field trials. None by default.
    fn get_extra_feature_overrides(&self, _command_line: &CommandLine) -> Vec<(Feature, bool)> {
        Vec::new()
    }
}
