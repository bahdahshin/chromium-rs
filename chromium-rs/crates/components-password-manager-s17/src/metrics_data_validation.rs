// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/metrics_data_validation.{h,cc}`.
//!
//! The features and parameters of these pseudo metrics are read from a
//! `FeatureList` that the caller passes in, as there is no global list.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;

/// `metrics::internal`.
pub mod internal {
    use super::*;

    /// `kPseudoMetricsEffectFeature`.
    pub static PSEUDO_METRICS_EFFECT_FEATURE: Feature = Feature {
        name: "UMAPseudoMetricsEffect",
        enabled_by_default: false,
    };

    /// `kMultiplicativeFactor`.
    pub static MULTIPLICATIVE_FACTOR: FeatureParam<f64> = FeatureParam {
        feature: &PSEUDO_METRICS_EFFECT_FEATURE,
        name: "multiplicative_factor",
        default: 1.0,
    };

    /// `kAdditiveFactor`. For time metrics, the value is in milliseconds.
    pub static ADDITIVE_FACTOR: FeatureParam<f64> = FeatureParam {
        feature: &PSEUDO_METRICS_EFFECT_FEATURE,
        name: "additive_factor",
        default: 0.0,
    };
}

/// `GetPseudoMetricsSample(double)`: `sample * multiplicative + additive`.
pub fn get_pseudo_metrics_sample(features: &FeatureList, sample: f64) -> f64 {
    sample * internal::MULTIPLICATIVE_FACTOR.get(features) + internal::ADDITIVE_FACTOR.get(features)
}

/// `GetPseudoMetricsSample(base::TimeDelta)`. The multiplicative factor scales
/// the delta, and the additive factor is added in milliseconds. Both steps
/// truncate toward zero, as the C++ conversions do.
pub fn get_pseudo_metrics_sample_time_delta(
    features: &FeatureList,
    sample: TimeDelta,
) -> TimeDelta {
    let scaled = TimeDelta::from_micros(
        (sample.in_micros() as f64 * internal::MULTIPLICATIVE_FACTOR.get(features)) as i64,
    );
    let additive_micros = (internal::ADDITIVE_FACTOR.get(features) * 1000.0) as i64;
    scaled + TimeDelta::from_micros(additive_micros)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn features_with(params: &[(&str, &str)]) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&internal::PSEUDO_METRICS_EFFECT_FEATURE, true);
        for (name, value) in params {
            features.set_param(&internal::PSEUDO_METRICS_EFFECT_FEATURE, name, value);
        }
        features
    }

    #[test]
    fn numeric() {
        let sample = 100.0;
        // When the feature is not enabled, |sample| should not be changed.
        assert_eq!(
            get_pseudo_metrics_sample(&FeatureList::default(), sample),
            sample
        );
        // Small effect size.
        let features = features_with(&[("multiplicative_factor", "1.02")]);
        assert!((get_pseudo_metrics_sample(&features, sample) - 102.0).abs() < 1e-9);
        // Big effect size and additive factor.
        let features =
            features_with(&[("multiplicative_factor", "1.10"), ("additive_factor", "5")]);
        assert!((get_pseudo_metrics_sample(&features, sample) - 115.0).abs() < 1e-9);
    }

    #[test]
    fn time_delta() {
        let sample = TimeDelta::from_millis(100);
        assert_eq!(
            get_pseudo_metrics_sample_time_delta(&FeatureList::default(), sample),
            sample
        );
        let features = features_with(&[("multiplicative_factor", "1.02")]);
        assert_eq!(
            get_pseudo_metrics_sample_time_delta(&features, sample),
            TimeDelta::from_millis(102)
        );
        let features =
            features_with(&[("multiplicative_factor", "1.10"), ("additive_factor", "5")]);
        assert_eq!(
            get_pseudo_metrics_sample_time_delta(&features, sample),
            TimeDelta::from_millis(115)
        );
    }
}
