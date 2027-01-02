// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `singular_ukm_entry`, the port of `singular_ukm_entry_unittest.cc`.
//!
//! `MultithreadedInterface` is not ported. It builds entries on a second thread
//! and drops them there. [`ukm_recorder::get`] returns the recorder of the
//! calling thread only, and the entry's `Drop` records through it, so the
//! entries of the second thread cannot reach the recorder of the test. The
//! sequence check of the C++ test is a `debug_assert` in [`SingularUkmEntry`].

use std::cell::RefCell;
use std::collections::BTreeMap;

use chromium_base::metrics_hashes::hash_metric_name;
use chromium_base::observers::ObserverList;
use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
use services_metrics_s1::ukm_source_id::{convert_to_source_id, SourceId, Type as SourceIdType};
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder::{
    self, AppType, Observer, UkmRecorder,
};
use services_tracing_s4::ukm_source::NavigationData;
use url_s2::gurl::GURL;

use super::{SingularEntry, SingularUkmEntry};

/// `builders::PageLoad`: the event `PageLoad` with the metric `CpuTime`.
const PAGE_LOAD_ENTRY_NAME: &str = "PageLoad";
const PAGE_LOAD_CPU_TIME_NAME: &str = "CpuTime";

/// Test metric value.
const TEST_CPU_TIME: i64 = 10;

/// The generated class `ukm::builders::PageLoad`.
struct PageLoad(UkmEntryBuilder);

impl PageLoad {
    /// `SetCpuTime`.
    fn set_cpu_time(&mut self, value: i64) {
        self.0.set_metric(PAGE_LOAD_CPU_TIME_NAME, value);
    }
}

impl SingularEntry for PageLoad {
    fn new_entry(source_id: SourceId) -> Self {
        Self(UkmEntryBuilder::new(source_id, PAGE_LOAD_ENTRY_NAME))
    }

    fn take_entry(&mut self) -> Option<Box<UkmEntry>> {
        self.0.base.take_entry()
    }
}

/// `ukm::TestUkmRecorder`: keeps the entries that are recorded.
#[derive(Default)]
struct TestUkmRecorder {
    observers: ObserverList<dyn Observer>,
    entries: RefCell<Vec<UkmEntry>>,
}

impl TestUkmRecorder {
    fn entries_count(&self) -> usize {
        self.entries.borrow().len()
    }

    /// `FilteredHumanReadableMetricForEntry(event, metric)`: for each entry of
    /// the event, its metrics that have the name `metric`.
    fn filtered_metrics_for_entry(
        &self,
        event_name: &str,
        metric_name: &str,
    ) -> Vec<BTreeMap<u64, i64>> {
        let event_hash = hash_metric_name(event_name);
        let metric_hash = hash_metric_name(metric_name);
        self.entries
            .borrow()
            .iter()
            .filter(|entry| entry.event_hash == event_hash)
            .map(|entry| {
                entry
                    .metrics
                    .iter()
                    .filter(|(hash, _)| **hash == metric_hash)
                    .map(|(hash, value)| (*hash, *value))
                    .collect()
            })
            .collect()
    }
}

impl UkmRecorder for TestUkmRecorder {
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }
    fn add_entry(&self, entry: Box<UkmEntry>) {
        self.entries.borrow_mut().push(*entry);
    }
    fn record_web_dx_features(&self, _: SourceId, _: &std::collections::BTreeSet<i32>, _: usize) {}
    fn update_source_url(&self, _: SourceId, _: &GURL) {}
    fn update_app_url(&self, _: SourceId, _: &GURL, _: AppType) {}
    fn record_navigation(&self, _: SourceId, _: &NavigationData) {}
    fn mark_source_for_deletion(&self, _: SourceId) {}
}

/// `TestAutoSetUkmRecorder`: sets the recorder of this thread for the life of
/// the object.
struct TestAutoSetUkmRecorder {
    recorder: std::rc::Rc<TestUkmRecorder>,
}

impl TestAutoSetUkmRecorder {
    fn new() -> Self {
        let recorder = std::rc::Rc::new(TestUkmRecorder::default());
        ukm_recorder::set_delegating_recorder(Some(recorder.clone()));
        Self { recorder }
    }
}

impl Drop for TestAutoSetUkmRecorder {
    fn drop(&mut self) {
        ukm_recorder::set_delegating_recorder(None);
    }
}

#[test]
fn interface_receives_entry_from_builder() {
    let ukm_recorder = TestAutoSetUkmRecorder::new();

    // Create an UKMEntry on this thread.
    let id1 = convert_to_source_id(1, SourceIdType::NavigationId);
    let event1 = SingularUkmEntry::<PageLoad>::create(id1);

    {
        let mut builder = event1.builder();
        builder.entry().set_cpu_time(1);
        // Destruction of the builder will submit the new entry to be stored.
    }

    {
        let mut builder = event1.builder();
        builder.entry().set_cpu_time(2);
        // This will send the new entry and overwrite the previously stored
        // entry.
    }

    {
        let mut builder = event1.builder();
        builder.entry().set_cpu_time(TEST_CPU_TIME);
        // This entry will be last sent entry and will be the entry that is
        // recorded.
    }

    // Resetting the entry will close the connection. During destruction of the
    // interface, the entry will be recorded by UKM.
    drop(event1);

    // Expect only the last UkmEntry to be recorded by UKM.
    assert_eq!(ukm_recorder.recorder.entries_count(), 1);

    // Collect the metrics recorded.
    let metrics = ukm_recorder
        .recorder
        .filtered_metrics_for_entry(PAGE_LOAD_ENTRY_NAME, PAGE_LOAD_CPU_TIME_NAME);

    // Check the number and value of the found metrics.
    assert_eq!(metrics.len(), 1);
    assert_eq!(metrics[0].len(), 1);
    assert_eq!(
        metrics[0].get(&hash_metric_name(PAGE_LOAD_CPU_TIME_NAME)),
        Some(&TEST_CPU_TIME)
    );
}
