// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `glic_instance_limit_calculator_unittest.cc`.

use cc_base_s3::memory_coordinator::MemoryLimit;
use chromium_base::feature::FeatureList;

use crate::glic_instance_limit_calculator::{
    calculate_awake_instances_limit, GLIC_MAX_AWAKE_INSTANCES,
};

struct FeatureParams {
    baseline_limit: usize,
    moderate_limit: usize,
    critical_limit: usize,
}

/// `SetUpFeatures`: the feature on, with its three parameters.
fn set_up_features(params: &FeatureParams) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&GLIC_MAX_AWAKE_INSTANCES, true);
    features.set_param(
        &GLIC_MAX_AWAKE_INSTANCES,
        "limit",
        &params.baseline_limit.to_string(),
    );
    features.set_param(
        &GLIC_MAX_AWAKE_INSTANCES,
        "moderate_pressure_limit",
        &params.moderate_limit.to_string(),
    );
    features.set_param(
        &GLIC_MAX_AWAKE_INSTANCES,
        "critical_pressure_limit",
        &params.critical_limit.to_string(),
    );
    features
}

fn percent(value: i32) -> MemoryLimit {
    MemoryLimit::from_percent(value)
}

#[test]
fn zero_percentage_returns_critical_limit() {
    // At 0% memory budget, the limit is equal to the configured critical limit (2).
    let features = set_up_features(&FeatureParams {
        baseline_limit: 15,
        moderate_limit: 8,
        critical_limit: 2,
    });
    assert_eq!(
        calculate_awake_instances_limit(15, percent(0), &features),
        2
    );
}

#[test]
fn fifty_percentage_returns_moderate_limit() {
    // At 50% memory budget, the limit is equal to the moderate limit (8).
    let features = set_up_features(&FeatureParams {
        baseline_limit: 15,
        moderate_limit: 8,
        critical_limit: 1,
    });
    assert_eq!(
        calculate_awake_instances_limit(15, percent(50), &features),
        8
    );
}

#[test]
fn hundred_percentage_returns_baseline_limit() {
    // At 100% memory budget, the limit is equal to the full baseline limit (15).
    let features = set_up_features(&FeatureParams {
        baseline_limit: 15,
        moderate_limit: 8,
        critical_limit: 1,
    });
    assert_eq!(
        calculate_awake_instances_limit(15, percent(100), &features),
        15
    );
}

#[test]
fn interpolation_between_critical_and_moderate() {
    // At 25% memory budget (halfway between 0% and 50%), the limit is halfway
    // between the critical limit (2) and moderate limit (8): 2 + 0.5 * 6 = 5.
    let features = set_up_features(&FeatureParams {
        baseline_limit: 15,
        moderate_limit: 8,
        critical_limit: 2,
    });
    assert_eq!(
        calculate_awake_instances_limit(15, percent(25), &features),
        5
    );
}

#[test]
fn interpolation_between_moderate_and_baseline() {
    // At 75% memory budget (halfway between 50% and 100%), the limit is halfway
    // between the moderate limit (8) and baseline limit (15):
    // 8 + 0.5 * 7 = 11.5, rounded to 12.
    let features = set_up_features(&FeatureParams {
        baseline_limit: 15,
        moderate_limit: 8,
        critical_limit: 2,
    });
    assert_eq!(
        calculate_awake_instances_limit(15, percent(75), &features),
        12
    );
}

#[test]
fn extrapolation_above_hundred_percent() {
    // Above 100%, the limit extrapolates on the slope between 50% and 100%
    // (slope = (15 - 8) / 50 = 0.14 per percent).
    let features = set_up_features(&FeatureParams {
        baseline_limit: 15,
        moderate_limit: 8,
        critical_limit: 2,
    });
    // At 200%: 8 + (200 - 50) * 0.14 = 8 + 21 = 29.
    assert_eq!(
        calculate_awake_instances_limit(15, percent(200), &features),
        29
    );
    // At 150%: 8 + (150 - 50) * 0.14 = 8 + 14 = 22.
    assert_eq!(
        calculate_awake_instances_limit(15, percent(150), &features),
        22
    );
}

#[test]
fn monotonicity_clamping_prevents_inversion() {
    // If `critical_limit` is misconfigured to be greater than `moderate_limit`
    // (50 > 8), it is clamped down to `moderate_limit` (8), so that higher
    // memory pressure never results in a larger awake instances limit.
    let features = set_up_features(&FeatureParams {
        baseline_limit: 15,
        moderate_limit: 8,
        critical_limit: 50,
    });
    assert_eq!(
        calculate_awake_instances_limit(15, percent(0), &features),
        8
    );
}
