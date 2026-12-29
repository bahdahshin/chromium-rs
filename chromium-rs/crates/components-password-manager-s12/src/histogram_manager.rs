// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/library_support/histogram_manager.{h,cc}`.
//!
//! The C++ class is a `base::HistogramSnapshotManager`, which the global
//! `base::StatisticsRecorder` calls back with the delta of each histogram.
//! No crate has the global recorder, so [`StatisticsRecorder`] is the part of
//! it that this class uses. The caller supplies the recorder.

use std::sync::{Mutex, OnceLock, TryLockError};

use chromium_base::feature::FeatureList;
use chromium_base::metrics_hashes::hash_metric_name;
use chromium_proto::third_party::metrics_proto::chrome_user_metrics_extension::ChromeUserMetricsExtension;
use chromium_proto::wire::Message;
use components_metrics_s3::histogram_encoder::{
    encode_histogram_delta, histogram_denylist_hashes, HistogramSamples, MetricNameHasher,
};

/// `base::Histogram::kNoFlags`.
pub const NO_FLAGS: u32 = 0x0;

/// `base::Histogram::kUmaTargetedHistogramFlag`.
pub const UMA_TARGETED_HISTOGRAM_FLAG: u32 = 0x1;

/// The part of `base::StatisticsRecorder` that [`HistogramManager`] uses.
pub trait StatisticsRecorder {
    /// `base::StatisticsRecorder::PrepareDeltas(include_persistent,
    /// flags_to_set, required_flags, manager)`. For each histogram that has
    /// the `required_flags`, calls `record` with its name and the samples
    /// recorded since the previous call. `include_persistent` says whether the
    /// histograms in persistent storage are included, and `flags_to_set` is
    /// the flags that are set on the histograms.
    fn prepare_deltas(
        &mut self,
        include_persistent: bool,
        flags_to_set: u32,
        required_flags: u32,
        record: &mut dyn FnMut(&str, &dyn HistogramSamples),
    );
}

/// The state that [`HistogramManager::get_deltas`] uses under the lock.
struct State {
    /// Stores the protocol buffer representation for this log.
    uma_proto: ChromeUserMetricsExtension,
    recorder: Box<dyn StatisticsRecorder + Send>,
    /// The hashes of the histogram names that are not recorded.
    denylist: Vec<u64>,
}

/// The hash of a metric name, as `base::HashMetricName` gives it.
struct BaseMetricNameHasher;

impl MetricNameHasher for BaseMetricNameHasher {
    fn hash_metric_name(&self, name: &str) -> u64 {
        hash_metric_name(name)
    }
}

/// `metrics::HistogramManager`. It is the central controller for the
/// acquisition of log data, and it records the deltas for transmission to an
/// external server. The public functions are thread-safe.
pub struct HistogramManager {
    /// Guards `get_deltas()` and the data it uses, as `get_deltas_lock_` does.
    state: Mutex<State>,
}

/// The manager that [`HistogramManager::get_instance`] returns.
static INSTANCE: OnceLock<HistogramManager> = OnceLock::new();

/// `HistogramManager::RecordDelta`: encodes the delta of one histogram into
/// `uma_proto`, unless its name is in the denylist. The C++ override passes
/// `add_histogram_event()` as the place for each event; here the events are
/// appended to `uma_proto.histogram_event`.
fn record_delta(
    uma_proto: &mut ChromeUserMetricsExtension,
    denylist: &[u64],
    histogram_name: &str,
    snapshot: &dyn HistogramSamples,
) {
    let mut events = Vec::new();
    if encode_histogram_delta(
        histogram_name,
        snapshot,
        &BaseMetricNameHasher,
        denylist,
        &mut events,
    ) {
        uma_proto.histogram_event.extend(events);
    }
}

impl HistogramManager {
    /// Creates a manager that reads the deltas from `recorder`. The histograms
    /// in the denylist of `features` are left out, as in C++.
    pub fn new(recorder: Box<dyn StatisticsRecorder + Send>, features: &FeatureList) -> Self {
        let denylist = histogram_denylist_hashes(features, &BaseMetricNameHasher);
        Self {
            state: Mutex::new(State {
                uma_proto: ChromeUserMetricsExtension::default(),
                recorder,
                denylist,
            }),
        }
    }

    /// `HistogramManager::GetInstance()`. The C++ singleton is created on the
    /// first call. Here `init` creates the manager on the first call, and
    /// later calls ignore it and return the same manager.
    pub fn get_instance(init: impl FnOnce() -> HistogramManager) -> &'static HistogramManager {
        INSTANCE.get_or_init(init)
    }

    /// `GetDeltas`. Snapshots all histograms that are not in persistent
    /// storage, records their deltas in the protocol buffer, and writes the
    /// serialized protocol buffer into `data`. Returns false, and leaves `data`
    /// empty, if the serialization fails or another call holds the lock.
    pub fn get_deltas(&self, data: &mut Vec<u8>) -> bool {
        let mut guard = match self.state.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => {
                data.clear();
                return false;
            }
        };
        let State {
            uma_proto,
            recorder,
            denylist,
        } = &mut *guard;

        // Clear the protobuf between calls.
        *uma_proto = ChromeUserMetricsExtension::default();

        // "false" indicates to *not* include histograms held in persistent
        // storage on the assumption that they will be visible to the recipient
        // through other means.
        recorder.prepare_deltas(
            false,
            NO_FLAGS,
            UMA_TARGETED_HISTOGRAM_FLAG,
            &mut |histogram_name, snapshot| {
                record_delta(uma_proto, denylist.as_slice(), histogram_name, snapshot);
            },
        );

        let bytes = uma_proto.encode();
        if bytes.is_empty() || uma_proto.is_initialized() {
            *data = bytes;
            return true;
        }
        data.clear();
        false
    }
}

#[cfg(test)]
mod tests;
