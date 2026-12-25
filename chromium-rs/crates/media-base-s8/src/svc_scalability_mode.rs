// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/svc_scalability_mode.h` and `svc_scalability_mode.cc`.

use std::collections::BTreeSet;

/// The scalability modes of SVC (scalable video coding). The discriminants are
/// the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SVCScalabilityMode {
    L1T1 = 0,
    L1T2 = 1,
    L1T3 = 2,
    L2T1 = 3,
    L2T2 = 4,
    L2T3 = 5,
    L3T1 = 6,
    L3T2 = 7,
    L3T3 = 8,
    L2T1h = 9,
    L2T2h = 10,
    L2T3h = 11,
    S2T1 = 12,
    S2T2 = 13,
    S2T3 = 14,
    S2T1h = 15,
    S2T2h = 16,
    S2T3h = 17,
    S3T1 = 18,
    S3T2 = 19,
    S3T3 = 20,
    S3T1h = 21,
    S3T2h = 22,
    S3T3h = 23,
    L2T1Key = 24,
    L2T2Key = 25,
    L2T2KeyShift = 26,
    L2T3Key = 27,
    L2T3KeyShift = 28,
    L3T1Key = 29,
    L3T2Key = 30,
    L3T2KeyShift = 31,
    L3T3Key = 32,
    L3T3KeyShift = 33,
    L3T1h = 34,
    L3T2h = 35,
    L3T3h = 36,
}

/// The largest value of [`SVCScalabilityMode`], which is `L3T3h`.
pub const SVC_SCALABILITY_MODE_MAX_VALUE: SVCScalabilityMode = SVCScalabilityMode::L3T3h;

/// How the layers of a scalability mode predict from each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SVCInterLayerPredMode {
    /// Inter-layer prediction is disabled.
    Off = 0,
    /// Inter-layer prediction is enabled.
    On = 1,
    /// Inter-layer prediction is enabled for key pictures.
    OnKeyPic = 2,
}

/// The modes indexed by `inter_layer_pred * 9 + (spatial - 1) * 3 + (temporal -
/// 1)`, as in the C++ table.
const SVC_SCALABILITY_MODE_MAP: [SVCScalabilityMode; 3 * 3 * 3] = [
    // kOff.
    SVCScalabilityMode::L1T1,
    SVCScalabilityMode::L1T2,
    SVCScalabilityMode::L1T3,
    SVCScalabilityMode::S2T1,
    SVCScalabilityMode::S2T2,
    SVCScalabilityMode::S2T3,
    SVCScalabilityMode::S3T1,
    SVCScalabilityMode::S3T2,
    SVCScalabilityMode::S3T3,
    // kOn.
    SVCScalabilityMode::L1T1,
    SVCScalabilityMode::L1T2,
    SVCScalabilityMode::L1T3,
    SVCScalabilityMode::L2T1,
    SVCScalabilityMode::L2T2,
    SVCScalabilityMode::L2T3,
    SVCScalabilityMode::L3T1,
    SVCScalabilityMode::L3T2,
    SVCScalabilityMode::L3T3,
    // kOnKeyPic.
    SVCScalabilityMode::L1T1,
    SVCScalabilityMode::L1T2,
    SVCScalabilityMode::L1T3,
    SVCScalabilityMode::L2T1Key,
    SVCScalabilityMode::L2T2Key,
    SVCScalabilityMode::L2T3Key,
    SVCScalabilityMode::L3T1Key,
    SVCScalabilityMode::L3T2Key,
    SVCScalabilityMode::L3T3Key,
];

/// Returns the modes that the hardware encoder supports in the C++ test
/// configuration: the distinct values of the table, 21 modes.
///
/// # Panics
///
/// Panics if the table does not have 21 distinct modes. This is the C++
/// `CHECK_EQ`.
pub fn get_supported_scalability_modes_by_hw_encoder_for_testing() -> BTreeSet<SVCScalabilityMode> {
    let supported: BTreeSet<SVCScalabilityMode> =
        SVC_SCALABILITY_MODE_MAP.iter().copied().collect();
    assert_eq!(supported.len(), 21);
    supported
}

/// Returns the scalability mode for the given number of spatial and temporal
/// layers and the inter-layer prediction mode.
///
/// # Panics
///
/// Panics if `num_spatial_layers` is not in `1..=3`, if `num_temporal_layers`
/// is not in `1..=3`, or if the combination has no mode. These are the C++
/// `CHECK`s.
pub fn get_svc_scalability_mode(
    num_spatial_layers: usize,
    num_temporal_layers: usize,
    inter_layer_pred: SVCInterLayerPredMode,
) -> SVCScalabilityMode {
    assert!(0 < num_spatial_layers && num_spatial_layers <= 3);
    assert!(0 < num_temporal_layers && num_temporal_layers <= 3);
    let index =
        (inter_layer_pred as usize) * 9 + (num_spatial_layers - 1) * 3 + (num_temporal_layers - 1);
    match SVC_SCALABILITY_MODE_MAP.get(index) {
        Some(mode) => *mode,
        None => panic!("no scalability mode for the given layers"),
    }
}

/// Returns the name of the scalability mode, for example `"L1T2"`.
pub fn get_scalability_mode_name(scalability_mode: SVCScalabilityMode) -> &'static str {
    use SVCScalabilityMode::*;
    match scalability_mode {
        L1T1 => "L1T1",
        L1T2 => "L1T2",
        L1T3 => "L1T3",
        L2T1 => "L2T1",
        L2T2 => "L2T2",
        L2T3 => "L2T3",
        L3T1 => "L3T1",
        L3T2 => "L3T2",
        L3T3 => "L3T3",
        L2T1h => "L2T1h",
        L2T2h => "L2T2h",
        L2T3h => "L2T3h",
        S2T1 => "S2T1",
        S2T2 => "S2T2",
        S2T3 => "S2T3",
        S2T1h => "S2T1h",
        S2T2h => "S2T2h",
        S2T3h => "S2T3h",
        S3T1 => "S3T1",
        S3T2 => "S3T2",
        S3T3 => "S3T3",
        S3T1h => "S3T1h",
        S3T2h => "S3T2h",
        S3T3h => "S3T3h",
        L2T1Key => "L2T1_KEY",
        L2T2Key => "L2T2_KEY",
        L2T2KeyShift => "L2T2_KEY_SHIFT",
        L2T3Key => "L2T3_KEY",
        L2T3KeyShift => "L2T3_KEY_SHIFT",
        L3T1Key => "L3T1_KEY",
        L3T2Key => "L3T2_KEY",
        L3T2KeyShift => "L3T2_KEY_SHIFT",
        L3T3Key => "L3T3_KEY",
        L3T3KeyShift => "L3T3_KEY_SHIFT",
        L3T1h => "L3T1h",
        L3T2h => "L3T2h",
        L3T3h => "L3T3h",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_from_layers_and_prediction() {
        assert_eq!(
            get_svc_scalability_mode(1, 1, SVCInterLayerPredMode::Off),
            SVCScalabilityMode::L1T1
        );
        assert_eq!(
            get_svc_scalability_mode(2, 3, SVCInterLayerPredMode::Off),
            SVCScalabilityMode::S2T3
        );
        assert_eq!(
            get_svc_scalability_mode(3, 2, SVCInterLayerPredMode::On),
            SVCScalabilityMode::L3T2
        );
        assert_eq!(
            get_svc_scalability_mode(2, 1, SVCInterLayerPredMode::OnKeyPic),
            SVCScalabilityMode::L2T1Key
        );
        assert_eq!(
            get_svc_scalability_mode(3, 3, SVCInterLayerPredMode::OnKeyPic),
            SVCScalabilityMode::L3T3Key
        );
    }

    #[test]
    #[should_panic]
    fn zero_spatial_layers_panics() {
        get_svc_scalability_mode(0, 1, SVCInterLayerPredMode::Off);
    }

    #[test]
    #[should_panic]
    fn four_temporal_layers_panics() {
        get_svc_scalability_mode(1, 4, SVCInterLayerPredMode::On);
    }

    #[test]
    fn names() {
        assert_eq!(get_scalability_mode_name(SVCScalabilityMode::L1T2), "L1T2");
        assert_eq!(
            get_scalability_mode_name(SVCScalabilityMode::L2T2KeyShift),
            "L2T2_KEY_SHIFT"
        );
        assert_eq!(
            get_scalability_mode_name(SVCScalabilityMode::S3T3h),
            "S3T3h"
        );
        assert_eq!(
            get_scalability_mode_name(SVC_SCALABILITY_MODE_MAX_VALUE),
            "L3T3h"
        );
    }

    #[test]
    fn supported_modes_for_testing() {
        let modes = get_supported_scalability_modes_by_hw_encoder_for_testing();
        assert_eq!(modes.len(), 21);
        assert!(modes.contains(&SVCScalabilityMode::L3T3Key));
        assert!(!modes.contains(&SVCScalabilityMode::L2T2KeyShift));
    }
}
