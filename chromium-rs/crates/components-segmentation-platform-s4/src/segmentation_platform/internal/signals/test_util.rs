// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test doubles for the signal handler tests: the databases, the histogram
//! recorder and the user action recorder.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::{Time, TimeTicks};
use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s1::internal::database::ukm_types::{
    CleanupItem, UmaMetricEntry,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s2::internal::database::signal_database::{
    DbEntry, EntriesCallback, SignalDatabase, SuccessCallback,
};
use components_segmentation_platform_s2::internal::database::ukm_database::{
    QueryCallback, QueryList, UkmDatabase,
};
use services_metrics_s1::ukm_source_id::SourceId;
use url_s2::gurl::GURL;

use super::histogram_signal_handler::{
    HistogramSampleCallback, HistogramSampleRecorder, ScopedHistogramSampleObserver,
};
use super::user_action_signal_handler::{ActionCallback, UserActionRecorder};
use crate::segmentation_platform::internal::signals::histogram_signal_handler::HistogramSignalHandlerObserver;

/// The 64-bit FNV-1a hash of a name. `base::HashMetricName` (MD5) is not in any
/// crate, so the tests use this hash in its place, on both sides of each check.
pub struct TestHasher;

impl MetricNameHasher for TestHasher {
    fn hash_metric_name(&self, name: &str) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in name.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
}

/// The hash that the tests expect for `name`.
pub fn test_hash(name: &str) -> u64 {
    TestHasher.hash_metric_name(name)
}

/// A signal database that records the writes. The write callbacks run when
/// [`FakeSignalDatabase::run_pending_writes`] is called, as a task runner does,
/// or at once when `run_writes_immediately` is set.
#[derive(Default)]
pub struct FakeSignalDatabase {
    /// `(signal_type, name_hash, value)` of each write.
    pub writes: Vec<(SignalType, u64, Option<i32>)>,
    pub run_writes_immediately: bool,
    pending: Vec<SuccessCallback>,
}

impl FakeSignalDatabase {
    /// Runs the callbacks of the writes that are waiting, with `success`.
    pub fn run_pending_writes(&mut self, success: bool) {
        for callback in std::mem::take(&mut self.pending) {
            callback(success);
        }
    }
}

impl SignalDatabase for FakeSignalDatabase {
    fn initialize(&mut self, callback: SuccessCallback) {
        callback(true);
    }

    fn write_sample(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        value: Option<i32>,
        callback: SuccessCallback,
    ) {
        self.writes.push((signal_type, name_hash, value));
        if self.run_writes_immediately {
            callback(true);
        } else {
            self.pending.push(callback);
        }
    }

    // The handlers only write samples, so the reads report nothing.
    fn get_samples(
        &mut self,
        _signal_type: SignalType,
        _name_hash: u64,
        _start_time: Time,
        _end_time: Time,
        callback: EntriesCallback,
    ) {
        callback(Vec::new());
    }

    fn get_all_samples(&mut self) -> Option<&[DbEntry]> {
        None
    }

    fn delete_samples(
        &mut self,
        _signal_type: SignalType,
        _name_hash: u64,
        _end_time: Time,
        callback: SuccessCallback,
    ) {
        callback(true);
    }

    fn compact_samples_for_day(
        &mut self,
        _signal_type: SignalType,
        _name_hash: u64,
        _time: Time,
        callback: SuccessCallback,
    ) {
        callback(true);
    }
}

/// A UKM database that records the UMA metrics. The signal handlers only call
/// `add_uma_metric`; the other methods do nothing.
#[derive(Default)]
pub struct FakeUkmDatabase {
    /// `(profile_id, signal_type, name_hash, value)` of each UMA metric.
    pub uma_metrics: Vec<(String, SignalType, u64, i32)>,
}

impl UkmDatabase for FakeUkmDatabase {
    fn init_database(&mut self, callback: SuccessCallback) {
        callback(true);
    }

    fn store_ukm_entry(&mut self, _ukm_entry: Box<UkmEntry>) {}

    fn update_url_for_ukm_source(
        &mut self,
        _source_id: SourceId,
        _url: &GURL,
        _is_validated: bool,
        _profile_id: &str,
    ) {
    }

    fn on_url_validated(&mut self, _url: &GURL, _profile_id: &str) {}

    fn remove_urls(&mut self, _urls: &[GURL], _all_urls: bool) {}

    fn add_uma_metric(&mut self, profile_id: &str, row: &UmaMetricEntry) {
        self.uma_metrics
            .push((profile_id.to_string(), row.r#type, row.name_hash, row.value));
    }

    fn run_read_only_queries(&mut self, _queries: QueryList, callback: QueryCallback) {
        callback(None);
    }

    fn cleanup_old_entries(&mut self, _ukm_time_limit: Time, _uma_time_limit: Time) {}

    fn cleanup_items(&mut self, _profile_id: &str, _cleanup_items: Vec<CleanupItem>) {}

    fn commit_transaction_for_testing(&mut self) {}
}

type Registrations = Rc<RefCell<Vec<(u64, String, HistogramSampleCallback)>>>;

/// The registration of one histogram observer. It ends when dropped.
struct FakeObservation {
    id: u64,
    registrations: Weak<RefCell<Vec<(u64, String, HistogramSampleCallback)>>>,
}

impl Drop for FakeObservation {
    fn drop(&mut self) {
        if let Some(registrations) = self.registrations.upgrade() {
            registrations
                .borrow_mut()
                .retain(|(id, _, _)| *id != self.id);
        }
    }
}

/// A histogram recorder: [`FakeHistogramRecorder::record`] plays the part of
/// `UMA_HISTOGRAM_*`, and calls the observers of that histogram.
#[derive(Default)]
pub struct FakeHistogramRecorder {
    registrations: Registrations,
    next_id: Cell<u64>,
}

impl FakeHistogramRecorder {
    /// Records `sample` for `histogram_name`.
    pub fn record(&self, histogram_name: &str, sample: i32) {
        let callbacks: Vec<HistogramSampleCallback> = self
            .registrations
            .borrow()
            .iter()
            .filter(|(_, name, _)| name == histogram_name)
            .map(|(_, _, callback)| callback.clone())
            .collect();
        let hash = test_hash(histogram_name);
        for callback in callbacks {
            callback(histogram_name, hash, sample);
        }
    }

    /// The number of live observations.
    pub fn observation_count(&self) -> usize {
        self.registrations.borrow().len()
    }
}

impl HistogramSampleRecorder for FakeHistogramRecorder {
    fn add_histogram_sample_observer(
        &self,
        histogram_name: &str,
        callback: HistogramSampleCallback,
    ) -> ScopedHistogramSampleObserver {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        self.registrations
            .borrow_mut()
            .push((id, histogram_name.to_string(), callback));
        Box::new(FakeObservation {
            id,
            registrations: Rc::downgrade(&self.registrations),
        })
    }
}

/// A user action recorder: [`FakeUserActionRecorder::record_computed_action_at`]
/// plays the part of `base::RecordComputedActionAt`.
pub struct FakeUserActionRecorder {
    enabled: bool,
    callbacks: RefCell<Vec<ActionCallback>>,
}

impl FakeUserActionRecorder {
    /// `enabled` is whether `base::GetRecordActionTaskRunner()` is not null.
    pub fn new(enabled: bool) -> Self {
        FakeUserActionRecorder {
            enabled,
            callbacks: RefCell::new(Vec::new()),
        }
    }

    /// The number of registered action callbacks.
    pub fn callback_count(&self) -> usize {
        self.callbacks.borrow().len()
    }

    /// Calls each registered callback with the action.
    pub fn record_computed_action_at(&self, user_action: &str, action_time: TimeTicks) {
        let callbacks: Vec<ActionCallback> = self.callbacks.borrow().clone();
        for callback in callbacks {
            callback(user_action, action_time);
        }
    }
}

impl UserActionRecorder for FakeUserActionRecorder {
    fn has_record_action_task_runner(&self) -> bool {
        self.enabled
    }

    fn add_action_callback(&self, callback: ActionCallback) {
        self.callbacks.borrow_mut().push(callback);
    }

    fn remove_action_callback(&self, callback: &ActionCallback) {
        self.callbacks
            .borrow_mut()
            .retain(|registered| !Rc::ptr_eq(registered, callback));
    }
}

/// An observer that records the notifications.
#[derive(Default)]
pub struct RecordingHistogramObserver {
    pub calls: RefCell<Vec<(String, i32)>>,
}

impl HistogramSignalHandlerObserver for RecordingHistogramObserver {
    fn on_histogram_signal_updated(&self, histogram_name: &str, sample: i32) {
        self.calls
            .borrow_mut()
            .push((histogram_name.to_string(), sample));
    }
}
