// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/renderer_host/randomized_confidence_utils_unittest.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::token::SystemRandom;
use content_public_s1::content_features::NAVIGATION_CONFIDENCE_EPSILON;

use crate::randomized_confidence_utils::{
    generate_randomized_confidence_level, get_confidence_randomized_trigger_rate, ConfidenceLevel,
};

fn is_computed_confidence_in_expected_range(value: ConfidenceLevel) -> bool {
    value == ConfidenceLevel::High || value == ConfidenceLevel::Low
}

fn is_randomized_trigger_rate_in_expected_range(value: f64) -> bool {
    (0.0..=1.0).contains(&value)
}

#[test]
fn generate_randomized_confidence_level_no_noise() {
    let rng = SystemRandom;
    for input_value in [ConfidenceLevel::High, ConfidenceLevel::Low] {
        for _ in 0..1000 {
            let randomized_confidence =
                generate_randomized_confidence_level(&rng, 0.0, input_value);
            assert_eq!(randomized_confidence, input_value);
        }
    }
}

#[test]
fn generate_randomized_confidence_level_distribution() {
    let rng = SystemRandom;
    for input_value in [ConfidenceLevel::High, ConfidenceLevel::Low] {
        let mut match_count: i64 = 0;
        for _ in 0..1000 {
            let randomized_confidence =
                generate_randomized_confidence_level(&rng, 0.5, input_value);
            assert!(is_computed_confidence_in_expected_range(
                randomized_confidence
            ));
            if randomized_confidence == input_value {
                match_count += 1;
            }
        }
        // With an epsilon value of ~1.1, input_value is returned ~75% of the
        // time. Validate that this is the case allowing for some noise.
        assert!((750 - match_count).abs() <= 50, "match count {match_count}");
    }
}

#[test]
fn get_confidence_randomized_trigger_rate_in_range() {
    let features = FeatureList::default();
    let trigger_rate = get_confidence_randomized_trigger_rate(&features);
    assert!(is_randomized_trigger_rate_in_expected_range(trigger_rate));
}

#[test]
fn get_confidence_randomized_trigger_rate_all_noise() {
    let mut features = FeatureList::default();
    // Set the epsilon value to 0.0 to ensure we always get a randomly
    // generated value back.
    features.set_enabled(&NAVIGATION_CONFIDENCE_EPSILON, true);
    features.set_param(
        &NAVIGATION_CONFIDENCE_EPSILON,
        "navigation-confidence-epsilon-value",
        "0.0",
    );
    let trigger_rate = get_confidence_randomized_trigger_rate(&features);
    assert_eq!(1.0, trigger_rate);
}

#[test]
fn get_confidence_randomized_trigger_rate_no_noise() {
    let mut features = FeatureList::default();
    features.set_enabled(&NAVIGATION_CONFIDENCE_EPSILON, true);
    features.set_param(
        &NAVIGATION_CONFIDENCE_EPSILON,
        "navigation-confidence-epsilon-value",
        "18.0",
    );
    let trigger_rate = get_confidence_randomized_trigger_rate(&features);
    assert_eq!(0.0, trigger_rate);
}
