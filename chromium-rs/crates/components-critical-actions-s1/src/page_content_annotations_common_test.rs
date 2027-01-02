// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/page_content_annotations_common_unittest.cc`.

use chromium_base::feature::FeatureList;
use components_page_content_annotations_s1::page_content_annotations_features::{
    num_bits_for_rappor_metrics, PAGE_CONTENT_ANNOTATIONS_VALIDATION,
};

use crate::page_content_annotations_common::generate_rappor_noised_score;

#[test]
fn generate_rappor_noised_score_is_bounded() {
    let features = FeatureList::default();
    let num_buckets = 2f64.powf(f64::from(num_bits_for_rappor_metrics(&features))) as i64;

    // The noised score returned is the bucket index and therefore will be bounded
    // between 0 and the number of buckets.
    let noised_score_0 = generate_rappor_noised_score(&features, 0.0);
    assert!(noised_score_0 >= 0);
    assert!(noised_score_0 <= num_buckets);

    let noised_score_37 = generate_rappor_noised_score(&features, 0.37);
    assert!(noised_score_37 >= 0);
    assert!(noised_score_37 <= num_buckets);

    let noised_score_100 = generate_rappor_noised_score(&features, 1.0);
    assert!(noised_score_100 >= 0);
    assert!(noised_score_100 <= num_buckets);
}

#[test]
fn generate_noise_score_assigns_correct_buckets() {
    let mut features = FeatureList::default();
    // With noise probability at 0, `GenerateRapporNoisedScore` is purely a
    // bucketing function with deterministic output.
    features.set_enabled(&PAGE_CONTENT_ANNOTATIONS_VALIDATION, true);
    features.set_param(
        &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
        "num_bits_for_rappor_metrics",
        "4",
    );
    features.set_param(
        &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
        "noise_prob_for_rappor_metrics",
        "0.0",
    );

    // 4 bits gives 16 buckets. Bucket size = 100.0 / 16 = 6.25.
    assert_eq!(0, generate_rappor_noised_score(&features, 0.0));
    assert_eq!(0, generate_rappor_noised_score(&features, 0.06));
    assert_eq!(5, generate_rappor_noised_score(&features, 0.37));
    assert_eq!(15, generate_rappor_noised_score(&features, 0.99));
    // Edge case: 100 / 6.25 = 16.0, which should be capped at 15.
    assert_eq!(15, generate_rappor_noised_score(&features, 1.0));
}
