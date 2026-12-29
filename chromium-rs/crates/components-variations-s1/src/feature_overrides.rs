// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/feature_overrides.{h,cc}`.
//!
//! The C++ class registers its overrides on the `FeatureList` when it is
//! destroyed. `chromium_base` has no `RegisterExtraFeatureOverrides`, so the
//! overrides are applied with `set_enabled` in the same order. The C++
//! `replace_use_default_overrides` flag has no counterpart here.

use chromium_base::feature::{Feature, FeatureList};

/// Overrides the states of features on a `FeatureList`. The overrides are applied
/// when this value is dropped.
pub struct FeatureOverrides<'a> {
    feature_list: &'a mut FeatureList,
    /// Each override is a feature and whether it is enabled.
    overrides: Vec<(Feature, bool)>,
}

impl<'a> FeatureOverrides<'a> {
    pub fn new(feature_list: &'a mut FeatureList) -> Self {
        FeatureOverrides {
            feature_list,
            overrides: Vec::new(),
        }
    }

    /// Enables a feature, with a WebView-specific override.
    pub fn enable_feature(&mut self, feature: &Feature) {
        self.overrides.push((*feature, true));
    }

    /// Disables a feature, with a WebView-specific override.
    pub fn disable_feature(&mut self, feature: &Feature) {
        self.overrides.push((*feature, false));
    }
}

impl Drop for FeatureOverrides<'_> {
    fn drop(&mut self) {
        for (feature, enabled) in self.overrides.drain(..) {
            self.feature_list.set_enabled(&feature, enabled);
        }
    }
}
