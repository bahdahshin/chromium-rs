// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/library_support/histogram_manager_unittest.cc`.
//!
//! The C++ test records with `UMA_HISTOGRAM_ENUMERATION` into the global
//! `base::StatisticsRecorder`. Here the recorder is a fake. It keeps the
//! samples recorded since the last `PrepareDeltas`, as the global recorder
//! reports deltas. An enumeration sample `s` is one bucket `[s, s + 1)` with
//! count 1, as the linear buckets of the enumeration histogram give.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use chromium_base::feature::FeatureList;
use chromium_proto::third_party::metrics_proto::chrome_user_metrics_extension::ChromeUserMetricsExtension;
use chromium_proto::wire::Message;
use components_metrics_s3::histogram_encoder::HistogramSamples;

use super::{HistogramManager, StatisticsRecorder, NO_FLAGS, UMA_TARGETED_HISTOGRAM_FLAG};

/// The samples recorded since the last call, by histogram name and by sample.
type Pending = Arc<Mutex<BTreeMap<String, BTreeMap<i32, i32>>>>;

/// `UMA_HISTOGRAM_ENUMERATION(name, sample, boundary)` with the fake recorder.
fn record_enumeration(pending: &Pending, name: &str, sample: i32) {
    let mut pending = pending
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *pending
        .entry(name.to_string())
        .or_default()
        .entry(sample)
        .or_insert(0) += 1;
}

/// The recorder of the tests. Its histograms all have the UMA flag.
struct FakeRecorder {
    pending: Pending,
}

/// The snapshot of one enumeration sample.
struct EnumerationSamples {
    sample: i32,
    count: i32,
}

impl HistogramSamples for EnumerationSamples {
    fn sum(&self) -> i64 {
        i64::from(self.sample) * i64::from(self.count)
    }

    fn total_count(&self) -> i64 {
        i64::from(self.count)
    }

    fn buckets(&self) -> Vec<(i32, i64, i32)> {
        vec![(self.sample, i64::from(self.sample) + 1, self.count)]
    }
}

impl StatisticsRecorder for FakeRecorder {
    fn prepare_deltas(
        &mut self,
        include_persistent: bool,
        flags_to_set: u32,
        required_flags: u32,
        record: &mut dyn FnMut(&str, &dyn HistogramSamples),
    ) {
        // The C++ call passes no persistent histograms, no flags to set, and
        // the UMA flag as the required flag.
        assert!(!include_persistent);
        assert_eq!(NO_FLAGS, flags_to_set);
        assert_eq!(UMA_TARGETED_HISTOGRAM_FLAG, required_flags);

        let deltas = std::mem::take(
            &mut *self
                .pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        for (name, samples) in &deltas {
            for (&sample, &count) in samples {
                record(name, &EnumerationSamples { sample, count });
            }
        }
    }
}

/// A new manager with its own fake recorder, which the test records into
/// through `pending`.
fn new_manager() -> (HistogramManager, Pending) {
    let pending: Pending = Arc::new(Mutex::new(BTreeMap::new()));
    let recorder = FakeRecorder {
        pending: Arc::clone(&pending),
    };
    let manager = HistogramManager::new(Box::new(recorder), &FeatureList::default());
    (manager, pending)
}

#[test]
fn histogram_bucket_fields() {
    let (manager, pending) = new_manager();

    // Capture histograms at the start of the test to avoid later GetDeltas()
    // calls picking them up.
    let mut data_init = Vec::new();
    manager.get_deltas(&mut data_init);

    // kNoFlags filter should record all histograms.
    record_enumeration(&pending, "UmaHistogramManager", 1);
    let mut data = Vec::new();
    assert!(manager.get_deltas(&mut data));
    assert!(!data.is_empty());

    let uma_proto =
        ChromeUserMetricsExtension::decode(&data).expect("the serialized log must parse");
    assert!(!data.is_empty());
    let histogram_proto = uma_proto
        .histogram_event
        .last()
        .expect("the log has a histogram event");
    assert_eq!(1, histogram_proto.bucket.len());
    let bucket = &histogram_proto.bucket[0];
    assert!(bucket.min() >= 0);
    assert!(bucket.max() >= 2);
    assert_eq!(1, bucket.count());

    record_enumeration(&pending, "UmaHistogramManager2", 2);
    let mut data2 = Vec::new();
    assert!(manager.get_deltas(&mut data2));
    assert!(!data2.is_empty());

    let uma_proto2 =
        ChromeUserMetricsExtension::decode(&data2).expect("the serialized log must parse");
    assert!(!data2.is_empty());
    let histogram_proto2 = uma_proto2
        .histogram_event
        .last()
        .expect("the log has a histogram event");
    assert_eq!(1, histogram_proto2.bucket.len());
    let bucket2 = &histogram_proto2.bucket[0];
    assert!(bucket2.min() >= 0);
    assert!(bucket2.max() >= 3);
    assert_eq!(1, bucket2.count());
}
