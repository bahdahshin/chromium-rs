// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/processing/feature_aggregator_impl.{h,cc}`.
//!
//! The C++ class is in no slice of its own: its interface is in the
//! `feature_aggregator` module of `components-segmentation-platform-s5`. Its
//! implementation is ported here, since the UMA feature processor tests need
//! it for their expected values.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s2::internal::database::signal_database::DbEntry;
use components_segmentation_platform_s5::segmentation_platform::internal::execution::processing::feature_aggregator::FeatureAggregator;

use crate::signal_sample_view::{Query, SignalSampleView};

/// `Bucketize`: the samples that fall in each bucket. The bucket of a sample is
/// the number of whole bucket durations between the sample and `end_time`.
/// Samples outside of the buckets are left out.
fn bucketize<'a>(
    bucket_count: u64,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &SignalSampleView<'a>,
) -> Vec<Vec<&'a DbEntry>> {
    let count = usize::try_from(bucket_count).unwrap_or(usize::MAX);
    let mut bucketized: Vec<Vec<&'a DbEntry>> = Vec::with_capacity(count.min(1024));
    bucketized.resize_with(count, Vec::new);
    for sample in samples.iter() {
        let time_since_now = end_time - sample.time;
        // `int bucket_index = time_since_now / bucket_duration;` in C++: the
        // quotient is an int64 that is cut to an int. A zero duration divides
        // by zero in C++; here the sample is left out.
        let Some(quotient) = time_since_now
            .in_micros()
            .checked_div(bucket_duration.in_micros())
        else {
            continue;
        };
        // Truncation to int, as the C++ assignment does.
        let bucket_index = quotient as i32;
        // Ignore out-of-bounds samples.
        let Ok(index) = usize::try_from(bucket_index) else {
            continue;
        };
        if index >= bucketized.len() {
            continue;
        }
        bucketized[index].push(sample);
    }
    bucketized
}

/// `SumValues`: the sum of the sample values, saturated to int64. For user
/// actions, the sum is the number of samples.
fn sum_values<'a>(signal_type: SignalType, samples: impl Iterator<Item = &'a DbEntry>) -> i64 {
    if signal_type == SignalType::USER_ACTION {
        return i64::try_from(samples.count()).unwrap_or(i64::MAX);
    }
    samples.fold(0i64, |sum, sample| {
        sum.saturating_add(i64::from(sample.value))
    })
}

/// `CountAggregation`.
fn count_aggregation(samples: &SignalSampleView<'_>) -> Vec<f32> {
    vec![samples.size() as f32]
}

/// `CountBooleanAggregation`.
fn count_boolean_aggregation(samples: &SignalSampleView<'_>) -> Vec<f32> {
    vec![if samples.size() > 0 { 1.0 } else { 0.0 }]
}

/// `BucketedCountAggregation`.
fn bucketed_count_aggregation(
    bucket_count: u64,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &SignalSampleView<'_>,
) -> Vec<f32> {
    bucketize(bucket_count, end_time, bucket_duration, samples)
        .iter()
        .map(|bucket| bucket.len() as f32)
        .collect()
}

/// `BucketedCountBooleanAggregation`.
fn bucketed_count_boolean_aggregation(
    bucket_count: u64,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &SignalSampleView<'_>,
) -> Vec<f32> {
    bucketize(bucket_count, end_time, bucket_duration, samples)
        .iter()
        .map(|bucket| if !bucket.is_empty() { 1.0 } else { 0.0 })
        .collect()
}

/// `BucketedCountBooleanTrueCountAggregation`: the number of buckets that have
/// a sample.
fn bucketed_count_boolean_true_count_aggregation(
    bucket_count: u64,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &SignalSampleView<'_>,
) -> Vec<f32> {
    let true_count = bucketize(bucket_count, end_time, bucket_duration, samples)
        .iter()
        .filter(|bucket| !bucket.is_empty())
        .count();
    vec![true_count as f32]
}

/// `BucketedCumulativeCountAggregation`: the running count of the buckets.
fn bucketed_cumulative_count_aggregation(
    bucket_count: u64,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &SignalSampleView<'_>,
) -> Vec<f32> {
    let mut cumulative_count: i64 = 0;
    let mut tensor_data = Vec::new();
    for bucket in bucketize(bucket_count, end_time, bucket_duration, samples) {
        let len = i64::try_from(bucket.len()).unwrap_or(i64::MAX);
        cumulative_count = cumulative_count.saturating_add(len);
        tensor_data.push(cumulative_count as f32);
    }
    tensor_data
}

/// `SumAggregation`.
fn sum_aggregation(signal_type: SignalType, samples: &SignalSampleView<'_>) -> Vec<f32> {
    vec![sum_values(signal_type, samples.iter()) as f32]
}

/// `SumBooleanAggregation`.
fn sum_boolean_aggregation(signal_type: SignalType, samples: &SignalSampleView<'_>) -> Vec<f32> {
    vec![if sum_values(signal_type, samples.iter()) > 0 {
        1.0
    } else {
        0.0
    }]
}

/// `BucketedSumAggregation`.
fn bucketed_sum_aggregation(
    signal_type: SignalType,
    bucket_count: u64,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &SignalSampleView<'_>,
) -> Vec<f32> {
    bucketize(bucket_count, end_time, bucket_duration, samples)
        .iter()
        .map(|bucket| sum_values(signal_type, bucket.iter().copied()) as f32)
        .collect()
}

/// `BucketedSumBooleanAggregation`.
fn bucketed_sum_boolean_aggregation(
    signal_type: SignalType,
    bucket_count: u64,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &SignalSampleView<'_>,
) -> Vec<f32> {
    bucketize(bucket_count, end_time, bucket_duration, samples)
        .iter()
        .map(|bucket| {
            if sum_values(signal_type, bucket.iter().copied()) > 0 {
                1.0
            } else {
                0.0
            }
        })
        .collect()
}

/// `BucketedSumBooleanTrueCountAggregation`: the number of buckets whose sum is
/// positive.
fn bucketed_sum_boolean_true_count_aggregation(
    signal_type: SignalType,
    bucket_count: u64,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &SignalSampleView<'_>,
) -> Vec<f32> {
    let mut true_count: i64 = 0;
    for bucket in bucketize(bucket_count, end_time, bucket_duration, samples) {
        if sum_values(signal_type, bucket.iter().copied()) > 0 {
            true_count = true_count.saturating_add(1);
        }
    }
    vec![true_count as f32]
}

/// `BucketedCumulativeSumAggregation`: the running sum of the buckets.
fn bucketed_cumulative_sum_aggregation(
    signal_type: SignalType,
    bucket_count: u64,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &SignalSampleView<'_>,
) -> Vec<f32> {
    let mut cumulative_sum: i64 = 0;
    let mut tensor_data = Vec::new();
    for bucket in bucketize(bucket_count, end_time, bucket_duration, samples) {
        let bucket_sum = sum_values(signal_type, bucket.iter().copied());
        cumulative_sum = cumulative_sum.saturating_add(bucket_sum);
        tensor_data.push(cumulative_sum as f32);
    }
    tensor_data
}

/// `FeatureAggregatorImpl`: computes the floats of a UMA feature from its
/// samples, for each aggregation type.
#[derive(Clone, Copy, Debug, Default)]
pub struct FeatureAggregatorImpl;

impl FeatureAggregatorImpl {
    /// `FeatureAggregatorImpl()`.
    pub fn new() -> Self {
        Self
    }
}

impl FeatureAggregator for FeatureAggregatorImpl {
    /// `Process(...)`. The C++ `UNKNOWN` case is a NOTREACHED. Here it gives
    /// `None`, which is the result for an aggregation that cannot be applied.
    #[allow(clippy::too_many_arguments)]
    fn process(
        &self,
        signal_type: SignalType,
        name_hash: u64,
        aggregation: Aggregation,
        bucket_count: u64,
        start_time: &Time,
        end_time: &Time,
        bucket_duration: &TimeDelta,
        accepted_enum_ids: &[i32],
        all_samples: &[DbEntry],
    ) -> Option<Vec<f32>> {
        let query = Query::new(
            signal_type,
            name_hash,
            *start_time,
            *end_time,
            accepted_enum_ids.to_vec(),
        );
        let samples = SignalSampleView::new(all_samples, Some(&query));
        let end = *end_time;
        let duration = *bucket_duration;
        match aggregation {
            Aggregation::UNKNOWN => None,
            Aggregation::COUNT => Some(count_aggregation(&samples)),
            Aggregation::COUNT_BOOLEAN => Some(count_boolean_aggregation(&samples)),
            Aggregation::BUCKETED_COUNT => Some(bucketed_count_aggregation(
                bucket_count,
                end,
                duration,
                &samples,
            )),
            Aggregation::BUCKETED_COUNT_BOOLEAN => Some(bucketed_count_boolean_aggregation(
                bucket_count,
                end,
                duration,
                &samples,
            )),
            Aggregation::BUCKETED_COUNT_BOOLEAN_TRUE_COUNT => {
                Some(bucketed_count_boolean_true_count_aggregation(
                    bucket_count,
                    end,
                    duration,
                    &samples,
                ))
            }
            Aggregation::BUCKETED_CUMULATIVE_COUNT => Some(bucketed_cumulative_count_aggregation(
                bucket_count,
                end,
                duration,
                &samples,
            )),
            Aggregation::SUM => Some(sum_aggregation(signal_type, &samples)),
            Aggregation::SUM_BOOLEAN => Some(sum_boolean_aggregation(signal_type, &samples)),
            Aggregation::BUCKETED_SUM => Some(bucketed_sum_aggregation(
                signal_type,
                bucket_count,
                end,
                duration,
                &samples,
            )),
            Aggregation::BUCKETED_SUM_BOOLEAN => Some(bucketed_sum_boolean_aggregation(
                signal_type,
                bucket_count,
                end,
                duration,
                &samples,
            )),
            Aggregation::BUCKETED_SUM_BOOLEAN_TRUE_COUNT => {
                Some(bucketed_sum_boolean_true_count_aggregation(
                    signal_type,
                    bucket_count,
                    end,
                    duration,
                    &samples,
                ))
            }
            Aggregation::BUCKETED_CUMULATIVE_SUM => Some(bucketed_cumulative_sum_aggregation(
                signal_type,
                bucket_count,
                end,
                duration,
                &samples,
            )),
            Aggregation::LATEST_OR_DEFAULT => {
                samples.last().map(|latest| vec![latest.value as f32])
            }
            // Values that the proto does not name, as UNKNOWN.
            _ => None,
        }
    }
}
