// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/platform_field_trials.h`: the hooks for
//! platform specific field trials. Each method does nothing by default, as in C++.

use chromium_base::feature::FeatureList;

use crate::entropy_provider::EntropyProviders;

/// Infrastructure for setting up platform specific field trials. Chrome and
/// WebView make use of it through their own implementations.
pub trait PlatformFieldTrials {
    /// Called once trials are set up, for platform-specific initialization.
    fn on_variations_setup_complete(&mut self) {}

    /// Creates field trials that the client code defines, rather than the
    /// variations server. Called after the server trials are set up. `has_seed`
    /// says whether a seed created the trials. Trials that should be visible to
    /// Google web properties should use the low entropy provider.
    fn set_up_client_side_field_trials(
        &mut self,
        _has_seed: bool,
        _entropy_providers: &EntropyProviders<'_>,
        _feature_list: &mut FeatureList,
    ) {
    }

    /// Registers feature overrides. Called after the server and client side trials
    /// are set up, before the feature list is initialized.
    fn register_feature_overrides(&mut self, _feature_list: &mut FeatureList) {}

    /// Enables the runtime mutable features. Called after the server and client
    /// side trials are set up, before the feature list is initialized.
    fn enable_runtime_mutable_features(&mut self, _feature_list: &mut FeatureList) {}
}
