// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/profile_metrics_service.h` and
//! `profile_metrics_service.cc`.
//!
//! The `base::UmaHistogram*` functions are global in C++. Here the samples go
//! to a [`Histograms`] that the caller passes in, which is also how tests read
//! them back. Each call records the sample under the base name, and again under
//! the base name with the profile suffix when there is one.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use components_feature_engagement_s1::keyed_service::KeyedService;

/// `ProfileMetricsContext`: the index of the profile, if there is one.
pub type ProfileMetricsContext = Option<usize>;

/// Profiles with a higher index than this share one combined histogram.
const MAX_PROFILE_INDEX_FOR_INDIVIDUAL_LOG: usize = 19;

/// `GetHistogramSuffix`: `.ProfileN`, or `.Profile20Plus` for the combined
/// histogram, or an empty string when there is no profile.
fn get_histogram_suffix(profile_index: Option<usize>) -> String {
    let Some(index) = profile_index else {
        return String::new();
    };
    // For all out of scope profiles, combine the results into a single histogram.
    if index > MAX_PROFILE_INDEX_FOR_INDIVIDUAL_LOG {
        return format!(".Profile{}Plus", MAX_PROFILE_INDEX_FOR_INDIVIDUAL_LOG + 1);
    }
    format!(".Profile{index}")
}

/// The sample that an exact linear histogram keeps: a sample at or above
/// `exclusive_max` is in the overflow bucket, which is reported as
/// `exclusive_max`. A negative sample is reported as 0 here.
fn exact_linear_bucket(sample: i64, exclusive_max: i64) -> i64 {
    if sample < 0 {
        0
    } else if sample >= exclusive_max {
        exclusive_max
    } else {
        sample
    }
}

/// `metrics::ProfileMetricsService`: logs per-profile UMA histograms.
#[derive(Debug)]
pub struct ProfileMetricsService {
    // The metrics suffix to append to the base histogram name for per-profile
    // histograms, eg. ".Profile1". May be empty, in which case no per-profile
    // histograms are logged.
    histogram_suffix: String,
    histograms: Histograms,
}

impl ProfileMetricsService {
    /// `ProfileMetricsService(context)`.
    pub fn new(context: ProfileMetricsContext, histograms: Histograms) -> Self {
        Self {
            histogram_suffix: get_histogram_suffix(context),
            histograms,
        }
    }

    /// Records `sample` under `name`, and under the suffixed name when there is
    /// a suffix. The C++ `StrCat({name, histogram_suffix_})` is `name + suffix`.
    fn record(&self, name: &str, sample: i64) {
        self.histograms.record(name, sample);
        if !self.histogram_suffix.is_empty() {
            self.histograms
                .record(&format!("{name}{}", self.histogram_suffix), sample);
        }
    }

    /// `UmaHistogramEnumeration(name, sample)`. The enumerator is recorded as
    /// its number, so the caller passes `as i64`. The C++ template reads
    /// `kMaxValue` from the enum type, which this form does not have: the
    /// sample is recorded as it is. Use
    /// [`Self::uma_histogram_enumeration_with_max`] for the C++ clamp.
    pub fn uma_histogram_enumeration(&self, name: &str, sample: i64) {
        self.record(name, sample);
    }

    /// `UmaHistogramEnumeration(name, sample)` for an enum whose `kMaxValue` is
    /// `max_value`. C++ reads that value from the type. Here the caller passes
    /// it, and a sample at or above `max_value + 1` is recorded at `max_value +
    /// 1`, the overflow bucket of `UmaHistogramExactLinear`.
    pub fn uma_histogram_enumeration_with_max(&self, name: &str, sample: i64, max_value: i64) {
        self.record(
            name,
            exact_linear_bucket(sample, max_value.saturating_add(1)),
        );
    }

    /// `UmaHistogramEnumeration(name, sample, enum_size)`. C++ checks that the
    /// sample is below `enum_size`, and then records through
    /// `UmaHistogramExactLinear`, which clamps a sample at or above `enum_size`.
    pub fn uma_histogram_enumeration_with_size(&self, name: &str, sample: i64, enum_size: i64) {
        self.record(name, exact_linear_bucket(sample, enum_size));
    }

    /// `UmaHistogramBoolean(name, sample)`: recorded as 0 or 1.
    pub fn uma_histogram_boolean(&self, name: &str, sample: bool) {
        self.record(name, i64::from(sample));
    }

    /// `UmaHistogramCounts100(name, sample)`.
    pub fn uma_histogram_counts100(&self, name: &str, sample: i32) {
        self.record(name, i64::from(sample));
    }

    /// `UmaHistogramCounts1000(name, sample)`.
    pub fn uma_histogram_counts1000(&self, name: &str, sample: i32) {
        self.record(name, i64::from(sample));
    }

    /// `UmaHistogramCounts10000(name, sample)`.
    pub fn uma_histogram_counts10000(&self, name: &str, sample: i32) {
        self.record(name, i64::from(sample));
    }

    /// `UmaHistogramCounts100000(name, sample)`.
    pub fn uma_histogram_counts100000(&self, name: &str, sample: i32) {
        self.record(name, i64::from(sample));
    }

    /// `UmaHistogramSparse(name, sample)`.
    pub fn uma_histogram_sparse(&self, name: &str, sample: i32) {
        self.record(name, i64::from(sample));
    }

    /// `UmaHistogramExactLinear(name, sample, exclusive_max)`.
    pub fn uma_histogram_exact_linear(&self, name: &str, sample: i32, exclusive_max: i32) {
        self.record(
            name,
            exact_linear_bucket(i64::from(sample), i64::from(exclusive_max)),
        );
    }

    /// `UmaHistogramCustomTimes(name, sample, min, max, buckets)`. The sample is
    /// recorded in milliseconds. The limits and the bucket count are not kept by
    /// the stand-in histograms.
    pub fn uma_histogram_custom_times(
        &self,
        name: &str,
        sample: TimeDelta,
        _min: TimeDelta,
        _max: TimeDelta,
        _buckets: usize,
    ) {
        self.record(name, sample.in_millis());
    }
}

impl KeyedService for ProfileMetricsService {}

#[cfg(test)]
mod tests {
    use super::*;

    /// The enumeration of the tests.
    #[derive(Clone, Copy)]
    enum TestEnum {
        Value1 = 0,
    }

    /// `HistogramTester::ExpectUniqueSample`: one sample value, seen `count`
    /// times, and nothing else in the histogram.
    fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64, count: usize) {
        assert_eq!(histograms.count(name, sample), count, "{name}");
        assert_eq!(histograms.total(name), count, "{name}");
    }

    /// The suffixed names that a stand-in cannot list: the individual profiles
    /// and the combined one. `GetTotalCountsForPrefix` is checked on these.
    fn suffixed_names(name: &str) -> Vec<String> {
        let mut names: Vec<String> = (0..=25).map(|i| format!("{name}.Profile{i}")).collect();
        names.push(format!("{name}.Profile20Plus"));
        names
    }

    #[test]
    fn logs_histograms_with_suffix() {
        let histograms = Histograms::default();
        let service = ProfileMetricsService::new(Some(1), histograms.clone());
        service.uma_histogram_enumeration("Test.Histogram", TestEnum::Value1 as i64);
        expect_unique_sample(&histograms, "Test.Histogram", TestEnum::Value1 as i64, 1);
        expect_unique_sample(
            &histograms,
            "Test.Histogram.Profile1",
            TestEnum::Value1 as i64,
            1,
        );
    }

    #[test]
    fn logs_combined_suffixed_histograms_if_index_is_too_high() {
        let histograms = Histograms::default();
        // 20 is higher than kMaxProfileIndexToLog (19).
        let service = ProfileMetricsService::new(Some(20), histograms.clone());
        service.uma_histogram_enumeration("Test.Histogram", TestEnum::Value1 as i64);
        expect_unique_sample(&histograms, "Test.Histogram", TestEnum::Value1 as i64, 1);
        expect_unique_sample(
            &histograms,
            "Test.Histogram.Profile20Plus",
            TestEnum::Value1 as i64,
            1,
        );

        // 21 is also higher than kMaxProfileIndexToLog (19). As in the C++ test,
        // the call goes through the first service.
        let service2 = ProfileMetricsService::new(Some(21), histograms.clone());
        assert_eq!(service2.histogram_suffix, ".Profile20Plus");
        service.uma_histogram_enumeration("Test.Histogram", TestEnum::Value1 as i64);
        expect_unique_sample(&histograms, "Test.Histogram", TestEnum::Value1 as i64, 2);
        // Ensures that the logging is combined for all contexts above
        // kMaxProfileIndexToLog.
        expect_unique_sample(
            &histograms,
            "Test.Histogram.Profile20Plus",
            TestEnum::Value1 as i64,
            2,
        );
    }

    #[test]
    fn does_not_log_suffixed_histograms_for_empty_context() {
        let histograms = Histograms::default();
        // This creates an empty context.
        let service = ProfileMetricsService::new(None, histograms.clone());
        service.uma_histogram_enumeration("Test.Histogram", TestEnum::Value1 as i64);
        expect_unique_sample(&histograms, "Test.Histogram", TestEnum::Value1 as i64, 1);
        // No other histograms with the same prefix should be logged.
        for name in suffixed_names("Test.Histogram") {
            assert_eq!(histograms.total(&name), 0, "{name}");
        }
    }

    #[test]
    fn uma_histogram_exact_linear_logs_to_base_and_suffixed_histograms() {
        let histograms = Histograms::default();
        let service = ProfileMetricsService::new(Some(1), histograms.clone());
        const EXCLUSIVE_MAX: i32 = 29;
        service.uma_histogram_exact_linear("Test.ExactLinear", 0, EXCLUSIVE_MAX);
        service.uma_histogram_exact_linear("Test.ExactLinear", 14, EXCLUSIVE_MAX);
        service.uma_histogram_exact_linear("Test.ExactLinear", 28, EXCLUSIVE_MAX);
        service.uma_histogram_exact_linear("Test.ExactLinear", 29, EXCLUSIVE_MAX);
        service.uma_histogram_exact_linear("Test.ExactLinear", 35, EXCLUSIVE_MAX);
        for name in ["Test.ExactLinear", "Test.ExactLinear.Profile1"] {
            assert_eq!(histograms.count(name, 0), 1, "{name}");
            assert_eq!(histograms.count(name, 14), 1, "{name}");
            assert_eq!(histograms.count(name, 28), 1, "{name}");
            assert_eq!(histograms.count(name, 29), 2, "{name}");
            assert_eq!(histograms.total(name), 5, "{name}");
        }
    }

    #[test]
    fn uma_histogram_enumeration_with_size_clamps_like_exact_linear() {
        let histograms = Histograms::default();
        let service = ProfileMetricsService::new(None, histograms.clone());
        // A sample at or above enum_size is recorded at enum_size, as in
        // UmaHistogramExactLinear.
        service.uma_histogram_enumeration_with_size("Test.Enum", 35, 29);
        expect_unique_sample(&histograms, "Test.Enum", 29, 1);
    }

    #[test]
    fn uma_histogram_enumeration_with_max_clamps_to_the_overflow_bucket() {
        let histograms = Histograms::default();
        let service = ProfileMetricsService::new(None, histograms.clone());
        // kMaxValue is 1, so the buckets are 0 and 1, and the overflow bucket
        // is 2.
        service.uma_histogram_enumeration_with_max("Test.Enum", 5, 1);
        service.uma_histogram_enumeration_with_max("Test.Enum", 1, 1);
        assert_eq!(histograms.count("Test.Enum", 2), 1);
        assert_eq!(histograms.count("Test.Enum", 1), 1);
        assert_eq!(histograms.total("Test.Enum"), 2);
    }

    #[test]
    fn uma_histogram_enumeration_records_the_sample_as_it_is() {
        let histograms = Histograms::default();
        let service = ProfileMetricsService::new(None, histograms.clone());
        // Without kMaxValue, the two-argument form has no bound to clamp at.
        service.uma_histogram_enumeration("Test.Enum", 5);
        expect_unique_sample(&histograms, "Test.Enum", 5, 1);
    }

    #[test]
    fn uma_histogram_exact_linear_does_not_log_suffixed_histogram_for_empty_context() {
        let histograms = Histograms::default();
        let service = ProfileMetricsService::new(None, histograms.clone());
        service.uma_histogram_exact_linear("Test.ExactLinear", 14, 29);
        expect_unique_sample(&histograms, "Test.ExactLinear", 14, 1);
        for name in suffixed_names("Test.ExactLinear") {
            assert_eq!(histograms.total(&name), 0, "{name}");
        }
    }
}
