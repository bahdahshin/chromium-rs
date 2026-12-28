// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/processing/feature_aggregator_impl.{h,cc}`.
//!
//! The C++ `NOTREACHED()` for `Aggregation::UNKNOWN` and for values that are
//! not in the enum returns `None` here: the aggregation comes from model
//! metadata, and a value that is not in the list must not end the process.
//! A bucket duration of zero makes every sample fall outside the buckets.
//! The C++ divides by zero there.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s2::internal::database::signal_database::DbEntry;
use components_segmentation_platform_s8::internal::database::signal_sample_view::{
    Query, SignalSampleView,
};
use components_segmentation_platform_s5::segmentation_platform::internal::execution::processing::feature_aggregator::FeatureAggregator;

/// `Bucketize`: the samples of each bucket. Bucket 0 is the most recent
/// interval, ending at `end_time`. Samples outside the buckets are ignored.
fn bucketize<'a>(
    bucket_count: usize,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &[&'a DbEntry],
) -> Vec<Vec<&'a DbEntry>> {
    let mut bucketized_samples: Vec<Vec<&'a DbEntry>> = vec![Vec::new(); bucket_count];
    for &sample in samples {
        let time_since_now = end_time - sample.time;
        // The C++ `TimeDelta / TimeDelta` is an int64 that is stored in an
        // `int`, which keeps the low 32 bits.
        let Some(quotient) = time_since_now
            .in_micros()
            .checked_div(bucket_duration.in_micros())
        else {
            continue;
        };
        let bucket_index = quotient as i32;
        // Ignore out-of-bounds samples.
        let Ok(index) = usize::try_from(bucket_index) else {
            continue;
        };
        if let Some(bucket) = bucketized_samples.get_mut(index) {
            bucket.push(sample);
        }
    }
    bucketized_samples
}

/// `SumValues`: the number of samples for user actions, otherwise the sum of
/// their values, which saturates.
fn sum_values(signal_type: SignalType, samples: &[&DbEntry]) -> i64 {
    if signal_type == SignalType::USER_ACTION {
        return i64::try_from(samples.len()).unwrap_or(i64::MAX);
    }
    samples.iter().fold(0i64, |sum, sample| {
        sum.saturating_add(i64::from(sample.value))
    })
}

/// `base::saturated_cast<int64_t>` of a count.
fn count_as_i64(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

/// `CountAggregation`.
fn count_aggregation(samples: &[&DbEntry]) -> Vec<f32> {
    vec![samples.len() as f32]
}

/// `CountBooleanAggregation`.
fn count_boolean_aggregation(samples: &[&DbEntry]) -> Vec<f32> {
    vec![if samples.is_empty() { 0.0 } else { 1.0 }]
}

/// `BucketedCountAggregation`.
fn bucketed_count_aggregation(
    bucket_count: usize,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &[&DbEntry],
) -> Vec<f32> {
    bucketize(bucket_count, end_time, bucket_duration, samples)
        .iter()
        .map(|bucket| bucket.len() as f32)
        .collect()
}

/// `BucketedCountBooleanAggregation`.
fn bucketed_count_boolean_aggregation(
    bucket_count: usize,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &[&DbEntry],
) -> Vec<f32> {
    bucketize(bucket_count, end_time, bucket_duration, samples)
        .iter()
        .map(|bucket| if bucket.is_empty() { 0.0 } else { 1.0 })
        .collect()
}

/// `BucketedCountBooleanTrueCountAggregation`.
fn bucketed_count_boolean_true_count_aggregation(
    bucket_count: usize,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &[&DbEntry],
) -> Vec<f32> {
    let mut true_count: i64 = 0;
    for bucket in bucketize(bucket_count, end_time, bucket_duration, samples) {
        if !bucket.is_empty() {
            true_count = true_count.saturating_add(1);
        }
    }
    vec![true_count as f32]
}

/// `BucketedCumulativeCountAggregation`.
fn bucketed_cumulative_count_aggregation(
    bucket_count: usize,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &[&DbEntry],
) -> Vec<f32> {
    let mut cumulative_count: i64 = 0;
    let mut tensor_data = Vec::new();
    for bucket in bucketize(bucket_count, end_time, bucket_duration, samples) {
        cumulative_count = cumulative_count.saturating_add(count_as_i64(bucket.len()));
        tensor_data.push(cumulative_count as f32);
    }
    tensor_data
}

/// `SumAggregation`.
fn sum_aggregation(signal_type: SignalType, samples: &[&DbEntry]) -> Vec<f32> {
    vec![sum_values(signal_type, samples) as f32]
}

/// `SumBooleanAggregation`.
fn sum_boolean_aggregation(signal_type: SignalType, samples: &[&DbEntry]) -> Vec<f32> {
    vec![if sum_values(signal_type, samples) > 0 {
        1.0
    } else {
        0.0
    }]
}

/// `BucketedSumAggregation`.
fn bucketed_sum_aggregation(
    signal_type: SignalType,
    bucket_count: usize,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &[&DbEntry],
) -> Vec<f32> {
    bucketize(bucket_count, end_time, bucket_duration, samples)
        .iter()
        .map(|bucket| sum_values(signal_type, bucket) as f32)
        .collect()
}

/// `BucketedSumBooleanAggregation`.
fn bucketed_sum_boolean_aggregation(
    signal_type: SignalType,
    bucket_count: usize,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &[&DbEntry],
) -> Vec<f32> {
    bucketize(bucket_count, end_time, bucket_duration, samples)
        .iter()
        .map(|bucket| {
            if sum_values(signal_type, bucket) > 0 {
                1.0
            } else {
                0.0
            }
        })
        .collect()
}

/// `BucketedSumBooleanTrueCountAggregation`.
fn bucketed_sum_boolean_true_count_aggregation(
    signal_type: SignalType,
    bucket_count: usize,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &[&DbEntry],
) -> Vec<f32> {
    let mut true_count: i64 = 0;
    for bucket in bucketize(bucket_count, end_time, bucket_duration, samples) {
        if sum_values(signal_type, &bucket) > 0 {
            true_count = true_count.saturating_add(1);
        }
    }
    vec![true_count as f32]
}

/// `BucketedCumulativeSumAggregation`.
fn bucketed_cumulative_sum_aggregation(
    signal_type: SignalType,
    bucket_count: usize,
    end_time: Time,
    bucket_duration: TimeDelta,
    samples: &[&DbEntry],
) -> Vec<f32> {
    let mut cumulative_sum: i64 = 0;
    let mut tensor_data = Vec::new();
    for bucket in bucketize(bucket_count, end_time, bucket_duration, samples) {
        cumulative_sum = cumulative_sum.saturating_add(sum_values(signal_type, &bucket));
        tensor_data.push(cumulative_sum as f32);
    }
    tensor_data
}

/// Core implementation of the [`FeatureAggregator`].
#[derive(Debug, Default)]
pub struct FeatureAggregatorImpl;

impl FeatureAggregatorImpl {
    /// `FeatureAggregatorImpl::FeatureAggregatorImpl`.
    pub fn new() -> Self {
        FeatureAggregatorImpl
    }
}

impl FeatureAggregator for FeatureAggregatorImpl {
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
        let view = SignalSampleView::new(
            all_samples,
            Some(Query::new(
                signal_type,
                name_hash,
                *start_time,
                *end_time,
                accepted_enum_ids.to_vec(),
            )),
        );
        let samples: Vec<&DbEntry> = view.iter().collect();
        let end_time = *end_time;
        let bucket_duration = *bucket_duration;
        // The buckets are allocated with this many entries, so a count that
        // does not fit in `usize` ends the aggregation.
        let buckets = || usize::try_from(bucket_count).ok();

        match aggregation {
            Aggregation::COUNT => Some(count_aggregation(&samples)),
            Aggregation::COUNT_BOOLEAN => Some(count_boolean_aggregation(&samples)),
            Aggregation::BUCKETED_COUNT => Some(bucketed_count_aggregation(
                buckets()?,
                end_time,
                bucket_duration,
                &samples,
            )),
            Aggregation::BUCKETED_COUNT_BOOLEAN => Some(bucketed_count_boolean_aggregation(
                buckets()?,
                end_time,
                bucket_duration,
                &samples,
            )),
            Aggregation::BUCKETED_COUNT_BOOLEAN_TRUE_COUNT => {
                Some(bucketed_count_boolean_true_count_aggregation(
                    buckets()?,
                    end_time,
                    bucket_duration,
                    &samples,
                ))
            }
            Aggregation::BUCKETED_CUMULATIVE_COUNT => Some(bucketed_cumulative_count_aggregation(
                buckets()?,
                end_time,
                bucket_duration,
                &samples,
            )),
            Aggregation::SUM => Some(sum_aggregation(signal_type, &samples)),
            Aggregation::SUM_BOOLEAN => Some(sum_boolean_aggregation(signal_type, &samples)),
            Aggregation::BUCKETED_SUM => Some(bucketed_sum_aggregation(
                signal_type,
                buckets()?,
                end_time,
                bucket_duration,
                &samples,
            )),
            Aggregation::BUCKETED_SUM_BOOLEAN => Some(bucketed_sum_boolean_aggregation(
                signal_type,
                buckets()?,
                end_time,
                bucket_duration,
                &samples,
            )),
            Aggregation::BUCKETED_SUM_BOOLEAN_TRUE_COUNT => {
                Some(bucketed_sum_boolean_true_count_aggregation(
                    signal_type,
                    buckets()?,
                    end_time,
                    bucket_duration,
                    &samples,
                ))
            }
            Aggregation::BUCKETED_CUMULATIVE_SUM => Some(bucketed_cumulative_sum_aggregation(
                signal_type,
                buckets()?,
                end_time,
                bucket_duration,
                &samples,
            )),
            Aggregation::LATEST_OR_DEFAULT => view
                .last()
                .and_then(|index| all_samples.get(index))
                .map(|sample| vec![sample.value as f32]),
            // `UNKNOWN` is `NOTREACHED()` in C++. Values outside the enum have
            // no case in the C++ switch.
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_BUCKET_DURATION: TimeDelta = TimeDelta::from_hours(3);
    const DEFAULT_BUCKET_COUNT: u64 = 6;

    fn now() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_days(19_000)
    }

    /// The samples of `value_samples()` of the C++ test, as (time, value).
    /// With the default bucket duration they end up in these buckets:
    /// bucket[0] = {1, 2}, bucket[1] = {3, 4, 5}, bucket[2] = {6, 7, 8, 9},
    /// bucket[3] = {10}, bucket[4] = {}, bucket[5] = {11, 12, 13, 14, 15}.
    fn value_samples() -> Vec<(Time, i32)> {
        let now = now();
        let one = TimeDelta::from_secs(1);
        let two = TimeDelta::from_secs(2);
        let three = TimeDelta::from_secs(3);
        let four = TimeDelta::from_secs(4);
        let d = DEFAULT_BUCKET_DURATION;
        vec![
            (now, 1),
            (now - one, 2),
            (now - d, 3),
            (now - d - one, 4),
            (now - d - two, 5),
            (now - d.mul(2), 6),
            (now - d.mul(2) - one, 7),
            (now - d.mul(2) - two, 8),
            (now - d.mul(2) - three, 9),
            (now - d.mul(3), 10),
            (now - d.mul(5), 11),
            (now - d.mul(5) - one, 12),
            (now - d.mul(5) - two, 13),
            (now - d.mul(5) - three, 14),
            (now - d.mul(5) - four, 15),
        ]
    }

    fn zero_value_samples() -> Vec<(Time, i32)> {
        value_samples()
            .into_iter()
            .map(|(time, _)| (time, 0))
            .collect()
    }

    fn verify(
        signal_type: SignalType,
        aggregation: Aggregation,
        bucket_count: u64,
        bucket_duration: TimeDelta,
        samples: &[(Time, i32)],
        expected: Option<Vec<f32>>,
    ) {
        let mut entries = Vec::new();
        let mut start_time = now();
        for &(time, value) in samples {
            entries.push(DbEntry {
                r#type: signal_type,
                name_hash: 123,
                time,
                value,
            });
            if start_time > time {
                start_time = time;
            }
        }
        let result = FeatureAggregatorImpl::new().process(
            signal_type,
            123,
            aggregation,
            bucket_count,
            &start_time,
            &now(),
            &bucket_duration,
            &[],
            &entries,
        );
        assert_eq!(expected, result);
    }

    fn verify_all_optional(
        signal_type: SignalType,
        aggregation: Aggregation,
        expected_value: Option<Vec<f32>>,
        expected_zero_value: Option<Vec<f32>>,
        expected_empty: Option<Vec<f32>>,
    ) {
        verify(
            signal_type,
            aggregation,
            DEFAULT_BUCKET_COUNT,
            DEFAULT_BUCKET_DURATION,
            &value_samples(),
            expected_value,
        );
        verify(
            signal_type,
            aggregation,
            DEFAULT_BUCKET_COUNT,
            DEFAULT_BUCKET_DURATION,
            &zero_value_samples(),
            expected_zero_value,
        );
        verify(
            signal_type,
            aggregation,
            DEFAULT_BUCKET_COUNT,
            DEFAULT_BUCKET_DURATION,
            &[],
            expected_empty,
        );
    }

    fn verify_all(
        signal_type: SignalType,
        aggregation: Aggregation,
        expected_value: Vec<f32>,
        expected_zero_value: Vec<f32>,
        expected_empty: Vec<f32>,
    ) {
        verify_all_optional(
            signal_type,
            aggregation,
            Some(expected_value),
            Some(expected_zero_value),
            Some(expected_empty),
        );
    }

    #[test]
    fn count_aggregation() {
        verify_all(
            SignalType::USER_ACTION,
            Aggregation::COUNT,
            vec![15.0],
            vec![15.0],
            vec![0.0],
        );
        verify_all(
            SignalType::HISTOGRAM_ENUM,
            Aggregation::COUNT,
            vec![15.0],
            vec![15.0],
            vec![0.0],
        );
        verify_all(
            SignalType::HISTOGRAM_VALUE,
            Aggregation::COUNT,
            vec![15.0],
            vec![15.0],
            vec![0.0],
        );
    }

    #[test]
    fn count_boolean_aggregation() {
        verify_all(
            SignalType::USER_ACTION,
            Aggregation::COUNT_BOOLEAN,
            vec![1.0],
            vec![1.0],
            vec![0.0],
        );
        verify_all(
            SignalType::HISTOGRAM_ENUM,
            Aggregation::COUNT_BOOLEAN,
            vec![1.0],
            vec![1.0],
            vec![0.0],
        );
        verify_all(
            SignalType::HISTOGRAM_VALUE,
            Aggregation::COUNT_BOOLEAN,
            vec![1.0],
            vec![1.0],
            vec![0.0],
        );
    }

    #[test]
    fn bucketed_count_aggregation() {
        let zeros = vec![0.0; 6];
        for signal_type in [
            SignalType::USER_ACTION,
            SignalType::HISTOGRAM_ENUM,
            SignalType::HISTOGRAM_VALUE,
        ] {
            verify_all(
                signal_type,
                Aggregation::BUCKETED_COUNT,
                vec![2.0, 3.0, 4.0, 1.0, 0.0, 5.0],
                vec![2.0, 3.0, 4.0, 1.0, 0.0, 5.0],
                zeros.clone(),
            );
        }
    }

    #[test]
    fn bucketed_count_boolean_aggregation() {
        let zeros = vec![0.0; 6];
        for signal_type in [
            SignalType::USER_ACTION,
            SignalType::HISTOGRAM_ENUM,
            SignalType::HISTOGRAM_VALUE,
        ] {
            verify_all(
                signal_type,
                Aggregation::BUCKETED_COUNT_BOOLEAN,
                vec![1.0, 1.0, 1.0, 1.0, 0.0, 1.0],
                vec![1.0, 1.0, 1.0, 1.0, 0.0, 1.0],
                zeros.clone(),
            );
        }
    }

    #[test]
    fn bucketed_count_boolean_true_count_aggregation() {
        for signal_type in [
            SignalType::USER_ACTION,
            SignalType::HISTOGRAM_ENUM,
            SignalType::HISTOGRAM_VALUE,
        ] {
            verify_all(
                signal_type,
                Aggregation::BUCKETED_COUNT_BOOLEAN_TRUE_COUNT,
                vec![5.0],
                vec![5.0],
                vec![0.0],
            );
        }
    }

    #[test]
    fn bucketed_cumulative_count_aggregation() {
        for signal_type in [
            SignalType::USER_ACTION,
            SignalType::HISTOGRAM_ENUM,
            SignalType::HISTOGRAM_VALUE,
        ] {
            verify_all(
                signal_type,
                Aggregation::BUCKETED_CUMULATIVE_COUNT,
                vec![2.0, 5.0, 9.0, 10.0, 10.0, 15.0],
                vec![2.0, 5.0, 9.0, 10.0, 10.0, 15.0],
                vec![0.0; 6],
            );
        }
    }

    #[test]
    fn sum_aggregation() {
        verify_all(
            SignalType::USER_ACTION,
            Aggregation::SUM,
            vec![15.0],
            vec![15.0],
            vec![0.0],
        );
        verify_all(
            SignalType::HISTOGRAM_ENUM,
            Aggregation::SUM,
            vec![120.0],
            vec![0.0],
            vec![0.0],
        );
        verify_all(
            SignalType::HISTOGRAM_VALUE,
            Aggregation::SUM,
            vec![120.0],
            vec![0.0],
            vec![0.0],
        );
    }

    #[test]
    fn sum_boolean_aggregation() {
        verify_all(
            SignalType::USER_ACTION,
            Aggregation::SUM_BOOLEAN,
            vec![1.0],
            vec![1.0],
            vec![0.0],
        );
        verify_all(
            SignalType::HISTOGRAM_ENUM,
            Aggregation::SUM_BOOLEAN,
            vec![1.0],
            vec![0.0],
            vec![0.0],
        );
        verify_all(
            SignalType::HISTOGRAM_VALUE,
            Aggregation::SUM_BOOLEAN,
            vec![1.0],
            vec![0.0],
            vec![0.0],
        );
    }

    #[test]
    fn bucketed_sum_aggregation() {
        verify_all(
            SignalType::USER_ACTION,
            Aggregation::BUCKETED_SUM,
            vec![2.0, 3.0, 4.0, 1.0, 0.0, 5.0],
            vec![2.0, 3.0, 4.0, 1.0, 0.0, 5.0],
            vec![0.0; 6],
        );
        for signal_type in [SignalType::HISTOGRAM_ENUM, SignalType::HISTOGRAM_VALUE] {
            verify_all(
                signal_type,
                Aggregation::BUCKETED_SUM,
                vec![3.0, 12.0, 30.0, 10.0, 0.0, 65.0],
                vec![0.0; 6],
                vec![0.0; 6],
            );
        }
    }

    #[test]
    fn bucketed_sum_boolean_aggregation() {
        verify_all(
            SignalType::USER_ACTION,
            Aggregation::BUCKETED_SUM_BOOLEAN,
            vec![1.0, 1.0, 1.0, 1.0, 0.0, 1.0],
            vec![1.0, 1.0, 1.0, 1.0, 0.0, 1.0],
            vec![0.0; 6],
        );
        for signal_type in [SignalType::HISTOGRAM_ENUM, SignalType::HISTOGRAM_VALUE] {
            verify_all(
                signal_type,
                Aggregation::BUCKETED_SUM_BOOLEAN,
                vec![1.0, 1.0, 1.0, 1.0, 0.0, 1.0],
                vec![0.0; 6],
                vec![0.0; 6],
            );
        }
    }

    #[test]
    fn bucketed_sum_boolean_true_count_aggregation() {
        verify_all(
            SignalType::USER_ACTION,
            Aggregation::BUCKETED_SUM_BOOLEAN_TRUE_COUNT,
            vec![5.0],
            vec![5.0],
            vec![0.0],
        );
        for signal_type in [SignalType::HISTOGRAM_ENUM, SignalType::HISTOGRAM_VALUE] {
            verify_all(
                signal_type,
                Aggregation::BUCKETED_SUM_BOOLEAN_TRUE_COUNT,
                vec![5.0],
                vec![0.0],
                vec![0.0],
            );
        }
    }

    #[test]
    fn bucketed_cumulative_sum_aggregation() {
        verify_all(
            SignalType::USER_ACTION,
            Aggregation::BUCKETED_CUMULATIVE_SUM,
            vec![2.0, 5.0, 9.0, 10.0, 10.0, 15.0],
            vec![2.0, 5.0, 9.0, 10.0, 10.0, 15.0],
            vec![0.0; 6],
        );
        for signal_type in [SignalType::HISTOGRAM_ENUM, SignalType::HISTOGRAM_VALUE] {
            verify_all(
                signal_type,
                Aggregation::BUCKETED_CUMULATIVE_SUM,
                vec![3.0, 15.0, 45.0, 55.0, 55.0, 120.0],
                vec![0.0; 6],
                vec![0.0; 6],
            );
        }
    }

    #[test]
    fn latest_or_default_aggregation() {
        for signal_type in [
            SignalType::USER_ACTION,
            SignalType::HISTOGRAM_ENUM,
            SignalType::HISTOGRAM_VALUE,
        ] {
            verify_all_optional(
                signal_type,
                Aggregation::LATEST_OR_DEFAULT,
                Some(vec![15.0]),
                Some(vec![0.0]),
                None,
            );
        }
    }

    #[test]
    fn bucketization_thresholds() {
        let now = now();
        let samples = vec![
            (now - TimeDelta::from_days(1), 1),
            (now - TimeDelta::from_days(1) - TimeDelta::from_secs(1), 2),
            (now - TimeDelta::from_days(1) + TimeDelta::from_secs(1), 3),
        ];
        let day = TimeDelta::from_days(1);
        verify(
            SignalType::USER_ACTION,
            Aggregation::BUCKETED_COUNT,
            2,
            day,
            &samples,
            Some(vec![1.0, 2.0]),
        );
        verify(
            SignalType::USER_ACTION,
            Aggregation::BUCKETED_SUM,
            2,
            day,
            &samples,
            Some(vec![1.0, 2.0]),
        );
        verify(
            SignalType::HISTOGRAM_ENUM,
            Aggregation::BUCKETED_COUNT,
            2,
            day,
            &samples,
            Some(vec![1.0, 2.0]),
        );
        verify(
            SignalType::HISTOGRAM_ENUM,
            Aggregation::BUCKETED_SUM,
            2,
            day,
            &samples,
            Some(vec![3.0, 3.0]),
        );
        verify(
            SignalType::HISTOGRAM_VALUE,
            Aggregation::BUCKETED_COUNT,
            2,
            day,
            &samples,
            Some(vec![1.0, 2.0]),
        );
        verify(
            SignalType::HISTOGRAM_VALUE,
            Aggregation::BUCKETED_SUM,
            2,
            day,
            &samples,
            Some(vec![3.0, 3.0]),
        );
    }

    #[test]
    fn buckets_out_of_bounds() {
        let now = now();
        let day = TimeDelta::from_days(1);
        let samples = vec![
            (now + day, 1),
            (now, 2),
            (now - day, 3),
            (now - day.mul(2), 4),
            (now - day.mul(3), 5),
        ];
        verify(
            SignalType::HISTOGRAM_VALUE,
            Aggregation::BUCKETED_COUNT,
            3,
            day,
            &samples,
            Some(vec![1.0, 1.0, 1.0]),
        );
        verify(
            SignalType::HISTOGRAM_VALUE,
            Aggregation::BUCKETED_SUM,
            3,
            day,
            &samples,
            Some(vec![2.0, 3.0, 4.0]),
        );
    }
}
