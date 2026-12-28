// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `binary_data_histogram`, ported from
//! `binary_data_histogram_unittest.cc`.

use super::*;
use components_signin_s1::buffer_view::ConstBufferView;

/// Builds a detector from `values`, as the C++ `make_detector` does.
fn make_detector(values: &[f64]) -> OutlierDetector {
    let mut detector = OutlierDetector::new();
    for &v in values {
        detector.add(v);
    }
    detector.prepare();
    detector
}

#[test]
fn outlier_detector_basic() {
    // No data: Should at least not cause error.
    let detector = make_detector(&[]);
    assert_eq!(0, detector.decide_outlier(0.0));

    // Single point: Trivially inert.
    let detector = make_detector(&[0.5]);
    assert_eq!(0, detector.decide_outlier(0.1));
    assert_eq!(0, detector.decide_outlier(0.5));
    assert_eq!(0, detector.decide_outlier(0.9));

    // Two identical points: StdDev is 0, so falls back to built-in tolerance.
    let detector = make_detector(&[0.5, 0.5]);
    assert_eq!(-1, detector.decide_outlier(0.3));
    assert_eq!(0, detector.decide_outlier(0.499));
    assert_eq!(0, detector.decide_outlier(0.5));
    assert_eq!(0, detector.decide_outlier(0.501));
    assert_eq!(1, detector.decide_outlier(0.7));

    // Two separate points: Outliner test is pretty lax.
    let detector = make_detector(&[0.4, 0.6]);
    assert_eq!(-1, detector.decide_outlier(0.2));
    assert_eq!(0, detector.decide_outlier(0.3));
    assert_eq!(0, detector.decide_outlier(0.5));
    assert_eq!(0, detector.decide_outlier(0.7));
    assert_eq!(1, detector.decide_outlier(0.8));

    // Sharpen distribution by clustering toward norm: Now test is stricter.
    let detector = make_detector(&[0.4, 0.47, 0.48, 0.49, 0.50, 0.51, 0.52, 0.6]);
    assert_eq!(-1, detector.decide_outlier(0.3));
    assert_eq!(0, detector.decide_outlier(0.4));
    assert_eq!(0, detector.decide_outlier(0.5));
    assert_eq!(0, detector.decide_outlier(0.6));
    assert_eq!(1, detector.decide_outlier(0.7));

    // Shift numbers around: Mean is 0.3, and data order scrambled.
    let detector = make_detector(&[0.28, 0.2, 0.31, 0.4, 0.29, 0.32, 0.27, 0.30]);
    assert_eq!(-1, detector.decide_outlier(0.0));
    assert_eq!(-1, detector.decide_outlier(0.1));
    assert_eq!(0, detector.decide_outlier(0.2));
    assert_eq!(0, detector.decide_outlier(0.3));
    assert_eq!(0, detector.decide_outlier(0.4));
    assert_eq!(1, detector.decide_outlier(0.5));
    assert_eq!(1, detector.decide_outlier(1.0));

    // Typical usage: Potential outlier would be part of original input data!
    let detector = make_detector(&[0.3, 0.29, 0.31, 0.0, 0.3, 0.32, 0.3, 0.29, 0.6]);
    assert_eq!(-1, detector.decide_outlier(0.0));
    assert_eq!(0, detector.decide_outlier(0.28));
    assert_eq!(0, detector.decide_outlier(0.29));
    assert_eq!(0, detector.decide_outlier(0.3));
    assert_eq!(0, detector.decide_outlier(0.31));
    assert_eq!(0, detector.decide_outlier(0.32));
    assert_eq!(1, detector.decide_outlier(0.6));
}

#[test]
fn binary_data_histogram_basic() {
    const UNINIT_SCORE: f64 = -1.0;
    static TEST_DATA: [u8; 11] = [2, 137, 42, 0, 0, 0, 7, 11, 1, 11, 255];
    let n = TEST_DATA.len();
    let region = ConstBufferView::new(&TEST_DATA);
    // Short to long.
    let mut prefix_histograms: Vec<BinaryDataHistogram> =
        (0..=n).map(|_| BinaryDataHistogram::new()).collect();
    // Long to short.
    let mut suffix_histograms: Vec<BinaryDataHistogram> =
        (0..=n).map(|_| BinaryDataHistogram::new()).collect();
    for i in 0..=n {
        // |prefix| and |suffix| split |region| at offset |i|.
        let prefix = ConstBufferView::from_range(&TEST_DATA, 0, i);
        let suffix = ConstBufferView::from_range(&TEST_DATA, i, n);
        assert_eq!(i, prefix.size());
        assert_eq!(n - i, suffix.size());
        assert_eq!(region.as_span().as_ptr(), prefix.as_span().as_ptr());
        assert_eq!(
            prefix.as_span().as_ptr().wrapping_add(prefix.size()),
            suffix.as_span().as_ptr()
        );
        assert_eq!(
            region.as_span().as_ptr().wrapping_add(region.size()),
            suffix.as_span().as_ptr().wrapping_add(suffix.size())
        );
        // If regions are smaller than 2 bytes then it is invalid. Else valid.
        assert_eq!(prefix.size() >= 2, prefix_histograms[i].compute(prefix));
        assert_eq!(suffix.size() >= 2, suffix_histograms[i].compute(suffix));
        // IsValid() returns the same results.
        assert_eq!(prefix.size() >= 2, prefix_histograms[i].is_valid());
        assert_eq!(suffix.size() >= 2, suffix_histograms[i].is_valid());
    }

    // Full-prefix = full-suffix = full data.
    assert_eq!(0.0, prefix_histograms[n].distance(&suffix_histograms[0]));
    assert_eq!(0.0, suffix_histograms[0].distance(&prefix_histograms[n]));

    // Testing heuristics without overreliance on implementation details.
    // Strict prefixes, in increasing size. Compare against full data.
    let mut prev_prefix_score = UNINIT_SCORE;
    for i in 2..n {
        let score = prefix_histograms[i].distance(&prefix_histograms[n]);
        // Positivity.
        assert!(score > 0.0);
        // Symmetry.
        assert_eq!(score, prefix_histograms[n].distance(&prefix_histograms[i]));
        // Distance should decrease as prefix gets nearer to full data.
        if prev_prefix_score != UNINIT_SCORE {
            assert!(score < prev_prefix_score);
        }
        prev_prefix_score = score;
    }

    // Strict suffixes, in decreasing size. Compare against full data.
    let mut prev_suffix_score = -1.0;
    for i in 1..=n - 2 {
        let score = suffix_histograms[i].distance(&suffix_histograms[0]);
        // Positivity.
        assert!(score > 0.0);
        // Symmetry.
        assert_eq!(score, suffix_histograms[0].distance(&suffix_histograms[i]));
        // Distance should increase as suffix gets farther from full data.
        if prev_suffix_score != UNINIT_SCORE {
            assert!(score > prev_suffix_score);
        }
        prev_suffix_score = score;
    }
}
