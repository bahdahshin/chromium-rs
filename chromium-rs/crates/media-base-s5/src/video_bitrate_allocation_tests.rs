// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_bitrate_allocation_unittest.cc`.

use super::*;

#[test]
fn constructor_defaults_mode_constant() {
    let allocation = VideoBitrateAllocation::default();
    assert_eq!(allocation.get_mode(), Mode::Constant);
}

#[test]
fn constructor_constant_bitrate_correct_mode() {
    let allocation = VideoBitrateAllocation::new(Mode::Constant);
    assert_eq!(allocation.get_mode(), Mode::Constant);
}

#[test]
fn constructor_variable_bitrate_correct_mode() {
    let allocation = VideoBitrateAllocation::new(Mode::Variable);
    assert_eq!(allocation.get_mode(), Mode::Variable);
}

#[test]
fn constructor_constant_bitrate_initializes_target_zero() {
    let allocation = VideoBitrateAllocation::default();
    assert_eq!(allocation.get_sum_bitrate().target_bps(), 0);
}

#[test]
fn constructor_variable_bitrate_initializes_target_zero() {
    let allocation = VideoBitrateAllocation::new(Mode::Variable);
    assert_eq!(allocation.get_sum_bitrate().target_bps(), 0);
}

#[test]
fn set_and_get() {
    let mut sum = 0u32;
    let mut layer_rate = 0u32;
    let mut allocation = VideoBitrateAllocation::default();
    for spatial_index in 0..MAX_SPATIAL_LAYERS {
        for temporal_index in 0..MAX_TEMPORAL_LAYERS {
            sum += layer_rate;
            assert!(allocation.set_bitrate(spatial_index, temporal_index, layer_rate));
            layer_rate += 1;
        }
    }
    assert_eq!(sum, allocation.get_sum_bps());

    layer_rate = 0;
    for spatial_index in 0..MAX_SPATIAL_LAYERS {
        for temporal_index in 0..MAX_TEMPORAL_LAYERS {
            assert_eq!(
                allocation.get_bitrate_bps(spatial_index, temporal_index),
                layer_rate
            );
            layer_rate += 1;
        }
    }
}

#[test]
fn set_bitrate_variable_bitrate_correct_sum() {
    let mut allocation = VideoBitrateAllocation::new(Mode::Variable);
    allocation.set_bitrate(0, 0, 1);
    allocation.set_bitrate(1, 0, 2);
    allocation.set_bitrate(0, 1, 3);
    allocation.set_bitrate(2, 2, 4);
    allocation.set_bitrate(1, 2, 5);

    assert_eq!(15, allocation.get_sum_bps());
}

#[test]
fn set_bitrate_peak_too_low_increases_peak() {
    let mut allocation = VideoBitrateAllocation::new(Mode::Variable);
    allocation.set_peak_bps(50);

    assert!(allocation.set_bitrate(0, 0, 1000));
    assert_eq!(allocation.get_sum_bitrate().peak_bps(), 1000);
}

#[test]
fn set_peak_bps_greater_than_sum_succeeds() {
    let mut allocation = VideoBitrateAllocation::new(Mode::Variable);
    allocation.set_bitrate(0, 0, 500);
    allocation.set_bitrate(0, 1, 500);
    allocation.set_bitrate(1, 0, 500);

    assert!(allocation.set_peak_bps(2000));
    assert_eq!(allocation.get_sum_bitrate().peak_bps(), 2000);
}

#[test]
fn set_peak_bps_equal_to_sum_succeeds() {
    let mut allocation = VideoBitrateAllocation::new(Mode::Variable);
    allocation.set_bitrate(0, 0, 400);
    allocation.set_bitrate(0, 1, 300);
    allocation.set_bitrate(1, 0, 300);

    assert_eq!(allocation.get_sum_bps(), 1000);

    assert!(allocation.set_peak_bps(1000));
    assert_eq!(allocation.get_sum_bitrate().peak_bps(), 1000);
}

#[test]
fn set_peak_bps_implicit_constant_bitrate_fails() {
    let mut allocation = VideoBitrateAllocation::default();
    assert!(!allocation.set_peak_bps(1));
}

#[test]
fn set_peak_bps_constant_bitrate_fails() {
    let mut allocation = VideoBitrateAllocation::new(Mode::Constant);
    assert!(!allocation.set_peak_bps(1));
}

#[test]
fn set_peak_bps_peak_less_than_sum_fails() {
    let mut allocation = VideoBitrateAllocation::new(Mode::Variable);
    allocation.set_bitrate(0, 0, 1000);

    assert!(!allocation.set_peak_bps(999));
}

#[test]
fn can_set_max_value() {
    let mut allocation = VideoBitrateAllocation::default();
    // Single cell containing max value.
    assert!(allocation.set_bitrate(0, 0, u32::MAX));
    // Setting to 0 is OK. Doesn't increase sum.
    assert!(allocation.set_bitrate(0, 1, 0));
    // Adding 1 will overflow.
    assert!(!allocation.set_bitrate(0, 2, 1));

    assert_eq!(u32::MAX, allocation.get_sum_bps());
}

#[test]
fn validates_sum_when_overwriting() {
    let mut allocation = VideoBitrateAllocation::default();
    // Fill up to max sum.
    assert!(allocation.set_bitrate(0, 0, u32::MAX - 2));
    assert!(allocation.set_bitrate(0, 1, 2));
    // This will overflow, old value kept.
    assert!(!allocation.set_bitrate(0, 1, 3));
    assert_eq!(allocation.get_bitrate_bps(0, 1), 2);
    // OK only since we subtract the previous 2.
    assert!(allocation.set_bitrate(0, 1, 1));
    assert_eq!(allocation.get_bitrate_bps(0, 1), 1);

    assert_eq!(u32::MAX - 1, allocation.get_sum_bps());
}

#[test]
fn can_copy_and_compare() {
    let mut allocation = VideoBitrateAllocation::default();
    assert!(allocation.set_bitrate(0, 0, 1000));
    assert!(allocation.set_bitrate(MAX_SPATIAL_LAYERS - 1, MAX_TEMPORAL_LAYERS - 1, 2000));

    let mut copy = allocation;
    assert_eq!(copy, allocation);
    copy.set_bitrate(0, 0, 0);
    assert_ne!(copy, allocation);
}

#[test]
fn to_string_form() {
    let mut allocation = VideoBitrateAllocation::default();
    assert!(allocation.set_bitrate(0, 0, 123));
    assert!(allocation.set_bitrate(0, 1, 456));
    assert!(allocation.set_bitrate(0, 2, 789));
    assert_eq!(
        allocation.to_string_form(),
        "active spatial layers: 1, {SL#0: {123, 456, 789}}, mode CBR"
    );

    // Add spatial layer.
    assert!(allocation.set_bitrate(1, 0, 789));
    assert!(allocation.set_bitrate(1, 1, 456));
    assert_eq!(
        allocation.to_string_form(),
        "active spatial layers: 2, {SL#0: {123, 456, 789}, SL#1: {789, 456}}, mode CBR"
    );

    // Reset the bottom spatial layer.
    assert!(allocation.set_bitrate(0, 0, 0));
    assert!(allocation.set_bitrate(0, 1, 0));
    assert!(allocation.set_bitrate(0, 2, 0));
    assert_eq!(
        allocation.to_string_form(),
        "active spatial layers: 1, {SL#1: {789, 456}}, mode CBR"
    );

    // Add one more spatial layer.
    assert!(allocation.set_bitrate(2, 0, 123));
    assert_eq!(
        allocation.to_string_form(),
        "active spatial layers: 2, {SL#1: {789, 456}, SL#2: {123}}, mode CBR"
    );

    // Reset all the spatial layers.
    assert!(allocation.set_bitrate(1, 0, 0));
    assert!(allocation.set_bitrate(1, 1, 0));
    assert!(allocation.set_bitrate(2, 0, 0));
    assert_eq!(allocation.to_string_form(), "Empty VideoBitrateAllocation");
}

#[test]
fn to_string_variable_bitrate_and_single_layer() {
    let mut allocation = VideoBitrateAllocation::new(Mode::Variable);
    allocation.set_bitrate(0, 0, 1);

    assert_eq!(
        allocation.to_string_form(),
        "active spatial layers: 1, {SL#0: {1}}, mode VBR with peak bps 1"
    );
}

#[test]
fn to_string_variable_bitrate_and_multi_layer() {
    let mut allocation = VideoBitrateAllocation::new(Mode::Variable);
    allocation.set_bitrate(0, 0, 1);
    allocation.set_bitrate(0, 1, 2);
    allocation.set_bitrate(0, 2, 3);
    allocation.set_bitrate(1, 0, 4);
    allocation.set_bitrate(1, 1, 5);
    allocation.set_bitrate(1, 2, 6);
    allocation.set_peak_bps(100);

    assert_eq!(
        allocation.to_string_form(),
        "active spatial layers: 2, {SL#0: {1, 2, 3}, SL#1: {4, 5, 6}}, mode VBR with peak bps 100"
    );
}
