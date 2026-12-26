// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/histogram_encoder.{h,cc}`: records the changes of one
//! histogram for transmission.
//!
//! The C++ calls `base::HashMetricName` (an MD5 digest) and `base::FeatureList`
//! globals. Here the hash is the trait [`MetricNameHasher`], which the caller
//! supplies, and the denylist is read from the [`FeatureList`] that is passed in.
//! The C++ `add_histogram_event` callback is replaced by the vector that the
//! new event is pushed onto, which is what the callback returns a slot in.

use chromium_base::feature::{Feature, FeatureList};
use chromium_proto::third_party::metrics_proto::histogram_event::{
    HistogramEventProto, HistogramEventProto_Bucket,
};

/// Allows specifying a list of histogram names (separated with a comma) to be
/// skipped/excluded during serialization of metrics logs. The histograms are
/// still recorded locally, they just are not put into logs.
pub const HISTOGRAM_DENYLIST: Feature = Feature {
    name: "HistogramDenylist",
    enabled_by_default: false,
};

/// The parameter of [`HISTOGRAM_DENYLIST`] that holds the comma-separated names.
pub const HISTOGRAM_DENYLIST_PARAM: &str = "histogram_denylist";

/// The denylist used when the feature is disabled or has no parameter. This is
/// the desktop default, which is the empty string. The Android and iOS default
/// is not ported.
const HISTOGRAM_DENYLIST_DEFAULT: &str = "";

/// `base::HashMetricName`: the 64-bit hash of a histogram name, which must be
/// the same in every process. The caller supplies it.
pub trait MetricNameHasher {
    /// Returns `base::HashMetricName(name)`.
    fn hash_metric_name(&self, name: &str) -> u64;
}

/// The read-only part of `base::HistogramSamples` that the encoder uses.
pub trait HistogramSamples {
    /// The sum of all samples.
    fn sum(&self) -> i64;

    /// The number of samples, summed over all buckets.
    fn total_count(&self) -> i64;

    /// The buckets as `(min, max, count)`, in order. Empty buckets are not
    /// returned, as the C++ iterator skips them.
    fn buckets(&self) -> Vec<(i32, i64, i32)>;
}

/// Returns the hashes of the histograms in the denylist, read from `features`.
///
/// The parameter is read only when the feature is enabled, as the C++
/// `FeatureParam` does. Names are split on commas, trimmed, and empty names
/// are dropped.
pub fn histogram_denylist_hashes(
    features: &FeatureList,
    hasher: &dyn MetricNameHasher,
) -> Vec<u64> {
    let value = if features.is_enabled(&HISTOGRAM_DENYLIST) {
        features
            .param(&HISTOGRAM_DENYLIST, HISTOGRAM_DENYLIST_PARAM)
            .unwrap_or(HISTOGRAM_DENYLIST_DEFAULT)
    } else {
        HISTOGRAM_DENYLIST_DEFAULT
    };
    // `base::kWhitespaceASCII` is the only whitespace that is trimmed.
    value
        .split(',')
        .map(|name| {
            name.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r'))
        })
        .filter(|name| !name.is_empty())
        .map(|name| hasher.hash_metric_name(name))
        .collect()
}

/// Records any changes (histogram deltas of counts from `snapshot`) for the
/// histogram `histogram_name` into `histogram_events`, as one new
/// [`HistogramEventProto`]. Returns false if the changes are not recorded, which
/// is the case when the histogram is in `denylist`.
pub fn encode_histogram_delta(
    histogram_name: &str,
    snapshot: &dyn HistogramSamples,
    hasher: &dyn MetricNameHasher,
    denylist: &[u64],
    histogram_events: &mut Vec<HistogramEventProto>,
) -> bool {
    debug_assert_ne!(0, snapshot.total_count());

    let name_hash = hasher.hash_metric_name(histogram_name);
    if denylist.contains(&name_hash) {
        return false;
    }

    let mut histogram_proto = HistogramEventProto {
        name_hash: Some(name_hash),
        ..Default::default()
    };
    if snapshot.sum() != 0 {
        histogram_proto.sum = Some(snapshot.sum());
    }

    // We will ignore the MAX_INT/infinite value in the last element of range[].
    for (min, max, count) in snapshot.buckets() {
        histogram_proto.bucket.push(HistogramEventProto_Bucket {
            min: Some(i64::from(min)),
            max: Some(max),
            // The default for count is 1 in the proto, so omit it in that case.
            count: (count != 1).then_some(i64::from(count)),
            ..Default::default()
        });
    }

    // Omit fields to save space (see rules in histogram_event.proto comments).
    let bucket_count = histogram_proto.bucket.len();
    for i in 0..bucket_count {
        let next_min = histogram_proto
            .bucket
            .get(i + 1)
            .map(HistogramEventProto_Bucket::min);
        if let Some(bucket) = histogram_proto.bucket.get_mut(i) {
            if next_min.is_some_and(|next| bucket.max() == next) {
                bucket.max = None;
            } else if bucket.max() == bucket.min() + 1 {
                bucket.min = None;
            }
        }
    }

    histogram_events.push(histogram_proto);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A histogram with explicit buckets, as the `SampleVector` of the C++ test.
    struct TestSamples {
        buckets: Vec<(i32, i64, i32)>,
    }

    impl HistogramSamples for TestSamples {
        fn sum(&self) -> i64 {
            self.buckets
                .iter()
                .map(|(min, _, count)| i64::from(*min) * i64::from(*count))
                .sum()
        }

        fn total_count(&self) -> i64 {
            self.buckets
                .iter()
                .map(|(_, _, count)| i64::from(*count))
                .sum()
        }

        fn buckets(&self) -> Vec<(i32, i64, i32)> {
            self.buckets.clone()
        }
    }

    /// Known answers: `base::HashMetricName` is the first 8 bytes of the MD5
    /// digest of the name, read as a big-endian number. The values below were
    /// computed from that definition for the names that the tests use.
    struct KnownHashes;

    impl MetricNameHasher for KnownHashes {
        fn hash_metric_name(&self, name: &str) -> u64 {
            match name {
                "Test" => 0x0cbc_6611_f554_0bd0,
                "Variations.FeatureAccess" => 0x9fff_acb8_058f_b1eb,
                "Variations.FeatureAccessEarly" => 0xbbf3_e133_8b9b_754c,
                "HistogramDenylistEntry" => 0x4d6e_3cdd_3876_a497,
                _ => 0,
            }
        }
    }

    #[test]
    fn histogram_bucket_fields() {
        // Buckets: 1-5, 5-7, 7-8, 8-9, 9-10, 10-11, 11-12. Samples are in 1-5,
        // 5-7, 8-9, 10-11 and 11-12.
        let samples = TestSamples {
            buckets: vec![(1, 5, 1), (5, 7, 1), (8, 9, 1), (10, 11, 1), (11, 12, 1)],
        };
        let mut events = Vec::new();
        assert!(encode_histogram_delta(
            "Test",
            &samples,
            &KnownHashes,
            &[],
            &mut events
        ));
        let Some(event) = events.last() else {
            panic!("no event was recorded");
        };
        // 1-5 becomes 1-/ (max is the same as the next min).
        assert_eq!(5, event.bucket.len());
        let b = |i: usize| event.bucket.get(i).cloned().unwrap_or_default();
        assert!(b(0).has_min());
        assert!(!b(0).has_max());
        assert_eq!(1, b(0).min());
        // 5-7 stays 5-7.
        assert!(b(1).has_min());
        assert!(b(1).has_max());
        assert_eq!(5, b(1).min());
        assert_eq!(7, b(1).max());
        // 8-9 becomes /-9 (min is the same as max - 1).
        assert!(!b(2).has_min());
        assert!(b(2).has_max());
        assert_eq!(9, b(2).max());
        // 10-11 becomes 10-/ (the omitted max is prioritized).
        assert!(b(3).has_min());
        assert!(!b(3).has_max());
        assert_eq!(10, b(3).min());
        // 11-12 becomes /-12 (the last record keeps its max).
        assert!(!b(4).has_min());
        assert!(b(4).has_max());
        assert_eq!(12, b(4).max());
    }

    #[test]
    fn histogram_denylist() {
        let samples = TestSamples {
            buckets: vec![(3, 5, 1)],
        };
        let mut events = Vec::new();

        // Desktop: the denylist is empty by default.
        let features = FeatureList::default();
        let denylist = histogram_denylist_hashes(&features, &KnownHashes);
        assert!(denylist.is_empty());
        assert!(encode_histogram_delta(
            "Variations.FeatureAccess",
            &samples,
            &KnownHashes,
            &denylist,
            &mut events
        ));
        assert!(encode_histogram_delta(
            "Variations.FeatureAccessEarly",
            &samples,
            &KnownHashes,
            &denylist,
            &mut events
        ));
        assert!(encode_histogram_delta(
            "Test",
            &samples,
            &KnownHashes,
            &denylist,
            &mut events
        ));
        assert_eq!(3, events.len());
        let Some(test_event) = events.last() else {
            panic!("no event was recorded");
        };
        assert!(test_event.has_name_hash());
        assert_eq!(KnownHashes.hash_metric_name("Test"), test_event.name_hash());
    }

    #[test]
    fn denylist_parameter_is_read_when_enabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&HISTOGRAM_DENYLIST, true);
        features.set_param(
            &HISTOGRAM_DENYLIST,
            HISTOGRAM_DENYLIST_PARAM,
            " HistogramDenylistEntry , ,Variations.FeatureAccess",
        );
        let denylist = histogram_denylist_hashes(&features, &KnownHashes);
        assert_eq!(
            denylist,
            vec![
                KnownHashes.hash_metric_name("HistogramDenylistEntry"),
                KnownHashes.hash_metric_name("Variations.FeatureAccess"),
            ]
        );
        let samples = TestSamples {
            buckets: vec![(3, 5, 1)],
        };
        let mut events = Vec::new();
        assert!(!encode_histogram_delta(
            "Variations.FeatureAccess",
            &samples,
            &KnownHashes,
            &denylist,
            &mut events
        ));
        assert!(events.is_empty());
    }
}
