// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/mirroring/service/mirroring_features.{h,cc}`.
//!
//! The features are `static`, and the parameters read the state of a
//! [`FeatureList`] that the caller passes in, where C++ reads a global list.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureParam};

/// Enables 60FPS support for Cast Mirroring sessions.
pub static CAST_STREAMING_60FPS: Feature = Feature {
    name: "CastStreaming60fps",
    enabled_by_default: false,
};

/// Killswitch for two stage offer change.
pub static CAST_STREAMING_OFFER_HARDWARE_FIRST: Feature = Feature {
    name: "CastStreamingOfferHardwareFirst",
    enabled_by_default: true,
};

/// If enabled, NV12 video frames are sent to the encoder without being
/// converted to I420 first.
pub static CAST_MIRRORING_NATIVE_NV12: Feature = Feature {
    name: "CastMirroringNativeNV12",
    enabled_by_default: false,
};

/// Killswitch for gradual bandwidth backoff and fast recovery on congestion.
pub static CAST_STREAMING_GRADUAL_BANDWIDTH_BACKOFF: Feature = Feature {
    name: "CastStreamingGradualBandwidthBackoff",
    enabled_by_default: true,
};

/// If enabled, offers DSCP marking to the receiver and marks RTP and RTCP
/// packets once the receiver accepts it.
pub static CAST_STREAMING_DSCP: Feature = Feature {
    name: "CastStreamingDscp",
    enabled_by_default: false,
};

/// If enabled, HiDPI capture is enabled for Cast Mirroring sessions.
pub static CAST_STREAMING_HI_DPI: Feature = Feature {
    name: "CastStreamingHiDPI",
    enabled_by_default: false,
};

/// Which video frame drops count as a congestion signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CongestionSignal {
    /// Frames dropped either before or after encoding.
    BeforeOrAfterEncoding,
    /// Frames dropped before encoding, because too many frames or too much media
    /// duration would be in flight. This is a lagging signal.
    BeforeEncoding,
    /// Encoded frames rejected by the Open Screen sender, for example because too
    /// much media duration is already in flight.
    AfterEncoding,
}

const CONGESTION_SIGNAL_OPTIONS: &[(&str, CongestionSignal)] = &[
    (
        "before_or_after_encoding",
        CongestionSignal::BeforeOrAfterEncoding,
    ),
    ("before_encoding", CongestionSignal::BeforeEncoding),
    ("after_encoding", CongestionSignal::AfterEncoding),
];

/// The parameters of `CAST_STREAMING_GRADUAL_BANDWIDTH_BACKOFF`. Values outside
/// of a sane range are clamped by the users of the parameters.
pub static CAST_STREAMING_CONGESTION_SIGNAL: EnumFeatureParam<CongestionSignal> =
    EnumFeatureParam {
        feature: &CAST_STREAMING_GRADUAL_BANDWIDTH_BACKOFF,
        name: "congestion_signal",
        default: CongestionSignal::BeforeOrAfterEncoding,
        options: CONGESTION_SIGNAL_OPTIONS,
    };

/// The fraction of the bandwidth estimate that may be used.
pub static CAST_STREAMING_GOOD_NETWORK_CITIZEN_FACTOR: FeatureParam<f64> = FeatureParam {
    feature: &CAST_STREAMING_GRADUAL_BANDWIDTH_BACKOFF,
    name: "good_network_citizen_factor",
    default: 0.8,
};

/// On congestion, the usable bandwidth is multiplied by a factor between the
/// minimum and the maximum backoff factor, depending on how far below it the
/// estimate is.
pub static CAST_STREAMING_MIN_BACKOFF_FACTOR: FeatureParam<f64> = FeatureParam {
    feature: &CAST_STREAMING_GRADUAL_BANDWIDTH_BACKOFF,
    name: "min_backoff_factor",
    default: 0.5,
};

/// See [`CAST_STREAMING_MIN_BACKOFF_FACTOR`].
pub static CAST_STREAMING_MAX_BACKOFF_FACTOR: FeatureParam<f64> = FeatureParam {
    feature: &CAST_STREAMING_GRADUAL_BANDWIDTH_BACKOFF,
    name: "max_backoff_factor",
    default: 0.85,
};

/// The per-update increase while recovering to the bandwidth in use before the
/// last backoff.
pub static CAST_STREAMING_FAST_RECOVERY_INCREASE: FeatureParam<f64> = FeatureParam {
    feature: &CAST_STREAMING_GRADUAL_BANDWIDTH_BACKOFF,
    name: "fast_recovery_increase",
    default: 1.5,
};

/// The per-update increase once the previous bandwidth has been recovered.
pub static CAST_STREAMING_CONSERVATIVE_INCREASE: FeatureParam<f64> = FeatureParam {
    feature: &CAST_STREAMING_GRADUAL_BANDWIDTH_BACKOFF,
    name: "conservative_increase",
    default: 1.1,
};

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;

    use super::*;

    #[test]
    fn default_states() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&CAST_STREAMING_60FPS));
        assert!(features.is_enabled(&CAST_STREAMING_OFFER_HARDWARE_FIRST));
        assert!(!features.is_enabled(&CAST_MIRRORING_NATIVE_NV12));
        assert!(features.is_enabled(&CAST_STREAMING_GRADUAL_BANDWIDTH_BACKOFF));
        assert!(!features.is_enabled(&CAST_STREAMING_DSCP));
        assert!(!features.is_enabled(&CAST_STREAMING_HI_DPI));
    }

    #[test]
    fn feature_names() {
        assert_eq!("CastStreaming60fps", CAST_STREAMING_60FPS.name);
        assert_eq!("CastStreamingDscp", CAST_STREAMING_DSCP.name);
        assert_eq!("CastStreamingHiDPI", CAST_STREAMING_HI_DPI.name);
    }

    #[test]
    fn congestion_signal_default_and_options() {
        let mut features = FeatureList::default();
        assert_eq!(
            CongestionSignal::BeforeOrAfterEncoding,
            CAST_STREAMING_CONGESTION_SIGNAL.get(&features)
        );
        features.set_param(
            &CAST_STREAMING_GRADUAL_BANDWIDTH_BACKOFF,
            "congestion_signal",
            "after_encoding",
        );
        assert_eq!(
            CongestionSignal::AfterEncoding,
            CAST_STREAMING_CONGESTION_SIGNAL.get(&features)
        );
        features.set_param(
            &CAST_STREAMING_GRADUAL_BANDWIDTH_BACKOFF,
            "congestion_signal",
            "unknown",
        );
        assert_eq!(
            CongestionSignal::BeforeOrAfterEncoding,
            CAST_STREAMING_CONGESTION_SIGNAL.get(&features)
        );
    }

    #[test]
    fn double_defaults_apply_when_unset() {
        let features = FeatureList::default();
        assert_eq!(
            0.8,
            CAST_STREAMING_GOOD_NETWORK_CITIZEN_FACTOR.get(&features)
        );
        assert_eq!(0.5, CAST_STREAMING_MIN_BACKOFF_FACTOR.get(&features));
        assert_eq!(0.85, CAST_STREAMING_MAX_BACKOFF_FACTOR.get(&features));
        assert_eq!(1.5, CAST_STREAMING_FAST_RECOVERY_INCREASE.get(&features));
        assert_eq!(1.1, CAST_STREAMING_CONSERVATIVE_INCREASE.get(&features));
    }
}
