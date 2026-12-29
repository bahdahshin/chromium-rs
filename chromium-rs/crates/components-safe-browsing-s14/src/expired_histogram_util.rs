// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/expired_histogram_util.{h,cc}`.
//!
//! `base::StatisticsRecorder` is not in any crate. The caller passes the
//! recorder as a [`RecordCheckerSink`], and the feature list is passed
//! explicitly, as in the rest of the port.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use components_metrics_s6::expired_histograms_checker::{
    ExpiredHistogramsChecker, RecordHistogramChecker,
};

/// The part of `base::StatisticsRecorder` that this file calls.
pub trait RecordCheckerSink {
    /// `StatisticsRecorder::SetRecordChecker`. The checker may borrow data
    /// from the caller, so its lifetime is only as long as the call's argument.
    fn set_record_checker(&mut self, checker: Box<dyn RecordHistogramChecker + '_>);
}

const EXPIRED_HISTOGRAM_LOGIC_FEATURE: Feature = Feature {
    name: "ExpiredHistogramLogic",
    enabled_by_default: false,
};

const ALLOWLIST_PARAM: FeatureParam<&'static str> = FeatureParam {
    feature: &EXPIRED_HISTOGRAM_LOGIC_FEATURE,
    name: "allowlist",
    default: "",
};

/// Enables the histogram expiry checker if it is enabled by field trial.
/// Histogram expiry is disabled by default so that unit tests do not fail
/// unexpectedly when a histogram expires.
pub fn enable_expiry_checker(
    features: &FeatureList,
    recorder: &mut dyn RecordCheckerSink,
    expired_histograms_hashes: &[u32],
) {
    if features.is_enabled(&EXPIRED_HISTOGRAM_LOGIC_FEATURE) {
        let allowlist = ALLOWLIST_PARAM.get_string(features);
        recorder.set_record_checker(Box::new(ExpiredHistogramsChecker::new(
            expired_histograms_hashes,
            &allowlist,
        )));
    }
}
