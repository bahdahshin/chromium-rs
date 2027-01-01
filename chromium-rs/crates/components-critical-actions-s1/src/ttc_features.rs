// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ttc/features.h` and `.cc`.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `ttc::kTtc`: enables the TTC feature.
pub const TTC: Feature = Feature {
    name: "Ttc",
    enabled_by_default: false,
};

/// `ttc::kTtcLiveRecipe`: controls model recipe selection for TTC live
/// streaming.
pub const TTC_LIVE_RECIPE: Feature = Feature {
    name: "TtcLiveRecipe",
    enabled_by_default: false,
};

/// `ttc::TtcLiveRecipe`: model choices for TTC streaming.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TtcLiveRecipe {
    #[default]
    Unspecified = 0,
    Fallback = 1,
    Default = 2,
}

/// The values of the `LiveRecipe` parameter, with their text.
const LIVE_RECIPE_OPTIONS: &[(&str, TtcLiveRecipe)] = &[
    ("unspecified", TtcLiveRecipe::Unspecified),
    ("fallback", TtcLiveRecipe::Fallback),
    ("default", TtcLiveRecipe::Default),
];

/// `ttc::kLiveRecipe`: the Finch-configurable model recipe for TTC streaming.
pub const LIVE_RECIPE: EnumFeatureParam<TtcLiveRecipe> = EnumFeatureParam {
    feature: &TTC_LIVE_RECIPE,
    name: "LiveRecipe",
    default: TtcLiveRecipe::Unspecified,
    options: LIVE_RECIPE_OPTIONS,
};

/// `ttc::kTtcSetupTimeout`: how long the backend has to respond to the session
/// setup request before the session ends with an error. 20 seconds by default.
pub const TTC_SETUP_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &TTC,
    name: "TtcSetupTimeout",
    default: TimeDelta::from_secs(20),
};
