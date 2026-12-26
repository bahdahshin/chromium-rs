// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/metrics/public/cpp/metrics_utils.h` and `.cc`.
//!
//! The bucket functions map a sample to the lower end of its histogram bucket.
//! Where the C++ converts a value to `int64_t` with `base::Clamp*`, this module
//! uses the saturating `as` conversions of Rust. They behave the same way: NaN
//! becomes 0, and values outside the range saturate.

/// `ukm::GetExponentialBucketMin`.
///
/// Returns 0 for samples that are not positive. `bucket_spacing` must be
/// greater than 1.
pub fn get_exponential_bucket_min(sample: i64, bucket_spacing: f64) -> i64 {
    debug_assert!(bucket_spacing > 1.0);
    if sample <= 0 {
        return 0;
    }
    // `sample` is rounded when it is converted to `f64`, so a sample close to
    // the `i64` max can land in a bucket whose lower end is 2^63. The `as`
    // conversion saturates that to the `i64` max, as `base::ClampCeil` does.
    let exponent = ((sample as f64).ln() / bucket_spacing.ln()).floor();
    bucket_spacing.powf(exponent).ceil() as i64
}

/// `ukm::GetExponentialBucketMinForUserTiming`.
pub fn get_exponential_bucket_min_for_user_timing(sample: i64) -> i64 {
    get_exponential_bucket_min(sample, 2.0)
}

/// `ukm::GetExponentialBucketMinForFineUserTiming`.
pub fn get_exponential_bucket_min_for_fine_user_timing(sample: i64) -> i64 {
    get_exponential_bucket_min(sample, 1.3)
}

/// `ukm::GetExponentialBucketMinForCounts1000`.
pub fn get_exponential_bucket_min_for_counts_1000(sample: i64) -> i64 {
    get_exponential_bucket_min(sample, 1.15)
}

/// `ukm::GetExponentialBucketMinForBytes`.
pub fn get_exponential_bucket_min_for_bytes(sample: i64) -> i64 {
    get_exponential_bucket_min(sample, 1.3)
}

/// `ukm::GetExponentialBucketMinForBytesUnder1KB`.
pub fn get_exponential_bucket_min_for_bytes_under_1kb(sample: i64) -> i64 {
    get_exponential_bucket_min(sample, 1.15)
}

/// `ukm::GetLinearBucketMin(int64_t, int32_t)`.
///
/// Rounds `sample` down to a multiple of `bucket_size`. For negative samples
/// the bucket is rounded away from zero. `bucket_size` must be positive. The
/// result saturates where the bucket's lower end is below the `i64` min.
pub fn get_linear_bucket_min(sample: i64, bucket_size: i32) -> i64 {
    debug_assert!(bucket_size > 0);
    let bucket_size = i64::from(bucket_size);
    let mut remainder = sample % bucket_size;
    if remainder < 0 {
        remainder += bucket_size;
    }
    sample.saturating_sub(remainder)
}

/// `ukm::GetLinearBucketMin(double, int32_t)`.
///
/// NaN is treated as 0, and samples outside the `i64` range saturate.
pub fn get_linear_bucket_min_f64(sample: f64, bucket_size: i32) -> i64 {
    get_linear_bucket_min(sample.floor() as i64, bucket_size)
}

/// `ukm::GetSemanticBucketMinForDurationTiming`.
///
/// Samples are milliseconds. Returns 0 for samples that are not positive.
pub fn get_semantic_bucket_min_for_duration_timing(mut sample: i64) -> i64 {
    if sample <= 0 {
        return 0;
    }
    const MILLISECONDS_PER_MINUTE: i64 = 60 * 1000;
    const MILLISECONDS_PER_TEN_MINUTES: i64 = 10 * MILLISECONDS_PER_MINUTE;
    const MILLISECONDS_PER_HOUR: i64 = 60 * MILLISECONDS_PER_MINUTE;
    const MILLISECONDS_PER_DAY: i64 = 24 * MILLISECONDS_PER_HOUR;
    let mut modulus: i64 = 1;
    // A duration longer than a day is bucketed exponentially by number of days.
    if sample > MILLISECONDS_PER_DAY {
        sample /= MILLISECONDS_PER_DAY;
        sample = get_exponential_bucket_min_for_user_timing(sample);
        return sample.saturating_mul(MILLISECONDS_PER_DAY);
    }

    if sample > MILLISECONDS_PER_HOUR {
        modulus = MILLISECONDS_PER_HOUR;
    } else if sample > MILLISECONDS_PER_TEN_MINUTES {
        modulus = MILLISECONDS_PER_TEN_MINUTES;
    } else if sample > MILLISECONDS_PER_MINUTE {
        modulus = MILLISECONDS_PER_MINUTE;
    } else if sample > 20000 {
        // Above 20s, 10s granularity.
        modulus = 10000;
    } else if sample > 5000 {
        // Above 5s, 1s granularity.
        modulus = 1000;
    } else if sample > 100 {
        // Above 100ms, 100ms granularity.
        modulus = 100;
    } else if sample > 10 {
        // Above 10ms, 10ms granularity.
        modulus = 10;
    }
    sample - (sample % modulus)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INT64_MIN: i64 = i64::MIN;
    const INT64_MAX: i64 = i64::MAX;

    #[test]
    fn test_get_linear_bucket_min_for_int_samples() {
        let cases: [(i64, i64, i32); 14] = [
            // Typical positive cases.
            (35, 38, 5),
            (50, 51, 50),
            (50, 99, 50),
            (20, 25, 10),
            // Negative samples.
            (-50, -45, 10),
            (-50, -48, 10),
            (-50, -41, 10),
            (-42, -41, 2),
            // Zero samples.
            (0, 0, 1),
            (0, 0, 10),
            // Samples at the `int64_t` limits.
            (INT64_MAX - 7, INT64_MAX, 10),
            (INT64_MIN + 8, INT64_MIN + 8, 10),
            (INT64_MIN, INT64_MIN + 7, 10),
            (INT64_MIN, INT64_MIN, 10),
        ];
        for (expected, sample, bucket_size) in cases {
            assert_eq!(
                expected,
                get_linear_bucket_min(sample, bucket_size),
                "sample {sample} bucket_size {bucket_size}"
            );
        }
    }

    #[test]
    fn test_get_linear_bucket_min_for_double_samples() {
        let inf = f64::INFINITY;
        let cases: [(i64, f64, i32); 14] = [
            (35, 38.0, 5),
            (50, 50.5, 50),
            (50, 99.5, 50),
            (20, 25.0, 10),
            (-50, -45.0, 10),
            (-42, -41.2, 2),
            (-42, -40.8, 2),
            // A double close to the next bucket never rounds up.
            (5, 9.95, 5),
            (INT64_MAX - 7, 1.0e30, 10),
            (INT64_MAX - 7, inf, 10),
            (INT64_MIN, -1.0e30, 10),
            (INT64_MIN, -inf, 10),
            // NaN is treated as 0.
            (0, f64::NAN, 10),
            (0, 0.0, 1),
        ];
        for (expected, sample, bucket_size) in cases {
            assert_eq!(
                expected,
                get_linear_bucket_min_f64(sample, bucket_size),
                "sample {sample} bucket_size {bucket_size}"
            );
        }
    }

    #[test]
    fn test_get_exponential_bucket_min_for_user_timing() {
        let cases: [(i64, i64); 10] = [
            (1, 1),
            (32, 38),
            (32, 51),
            (64, 99),
            (16, 25),
            (512, 1023),
            (1024, 1024),
            (1024, 1025),
            // Negative samples.
            (0, -45),
            // Zero samples.
            (0, 0),
        ];
        for (expected, sample) in cases {
            assert_eq!(
                expected,
                get_exponential_bucket_min_for_user_timing(sample),
                "sample {sample}"
            );
        }
    }

    #[test]
    fn test_get_exponential_bucket_min_near_int64_max() {
        let last_bucket_min: i64 = 1 << 62;
        assert!(get_exponential_bucket_min_for_user_timing(INT64_MAX - 1024) >= last_bucket_min);
        assert!(get_exponential_bucket_min_for_user_timing(INT64_MAX) >= last_bucket_min);
        for spacing in [1.05, 1.15, 1.3, 1.5] {
            assert!(
                get_exponential_bucket_min(INT64_MAX, spacing) > 0,
                "bucket_spacing {spacing}"
            );
        }
    }

    #[test]
    fn test_get_semantic_bucket_min_for_duration_timing() {
        let cases: [(i64, i64); 30] = [
            (0, 0),
            (0, -1),
            (0, -86400001),
            (0, INT64_MIN),
            // Per-ms bucketing (until 10ms).
            (3, 3),
            (9, 9),
            // Per-10ms bucketing (until 100ms).
            (10, 11),
            (70, 73),
            (90, 99),
            // Per-100ms bucketing (until 5s).
            (100, 101),
            (800, 899),
            (4900, 4999),
            // Per-second bucketing (until 20s).
            (1000, 1001),
            (6000, 6973),
            (19000, 19999),
            // Per-10s bucketing (until 1 minute).
            (20000, 20001),
            (40000, 48731),
            (50000, 59999),
            // Per-minute up to 10 minutes bucketing.
            (60000, 60001),
            (420000, 476532),
            (540000, 599999),
            // Per ten-minute up to 1 hour bucketing.
            (600000, 600001),
            (2400000, 2787923),
            (3000000, 3599999),
            // Per hour up to 1 day bucketing.
            (3600000, 3600001),
            (7200000, 9101234),
            (82800000, 86399999),
            // Exponential after 1 day bucketing.
            (86400000, 86400001),
            // 22 days, should bucket to 16 days.
            (1382400000, 1900856300),
            // 62 days, should bucket to 32 days.
            (2764800000, 2764805612),
        ];
        for (expected, sample) in cases {
            assert_eq!(
                expected,
                get_semantic_bucket_min_for_duration_timing(sample),
                "sample {sample}"
            );
        }
    }
}
