// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The index interface and the metrics that every index records (index.h/.cc).
//!
//! The C++ class is a mojo implementation of `mojom::Index`. Mojo is not in
//! this crate, so the methods are a Rust trait with the same callbacks. The
//! reporter is a trait too, because the C++ one is a mojo remote.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

use crate::shared_structs::{Backend, Data, IndexId, ResponseStatus, Result, SearchParams};

/// Called with the number of documents in the index.
pub type GetSizeCallback = Box<dyn FnOnce(u64)>;
pub type AddOrUpdateCallback = Box<dyn FnOnce()>;
/// Called with the number of documents that were deleted.
pub type DeleteCallback = Box<dyn FnOnce(u32)>;
/// Called with the number of documents that were deleted.
pub type UpdateDocumentsCallback = Box<dyn FnOnce(u32)>;
/// Called with the status and, if the search ran, the results.
pub type FindCallback = Box<dyn FnOnce(ResponseStatus, Option<Vec<Result>>)>;
pub type ClearIndexCallback = Box<dyn FnOnce()>;

/// Receives a report each time a search runs. `done` runs once the report is
/// recorded. Stands in for the `SearchMetricsReporter` mojo remote.
pub trait SearchMetricsReporter {
    fn on_search_performed(&self, index_id: IndexId, done: Box<dyn FnOnce()>);
}

/// The operations of an index (the `mojom::Index` methods).
pub trait Index {
    fn get_size(&self, callback: GetSizeCallback);
    fn add_or_update(&self, data: Vec<Data>, callback: AddOrUpdateCallback);
    fn delete(&self, ids: Vec<String>, callback: DeleteCallback);
    fn update_documents(&self, data: Vec<Data>, callback: UpdateDocumentsCallback);
    fn find(&self, query: &[u16], max_results: u32, callback: FindCallback);
    fn clear_index(&self, callback: ClearIndexCallback);
    /// Only accurate once the index has finished updating.
    fn get_index_size(&self) -> u32;
}

/// The histogram name prefix of an index.
fn index_id_based_histogram_prefix(index_id: IndexId) -> &'static str {
    match index_id {
        IndexId::CrosSettings => "LocalSearchService.CrosSettings",
        IndexId::HelpApp => "LocalSearchService.HelpApp",
        IndexId::HelpAppLauncher => "LocalSearchService.HelpAppLauncher",
        IndexId::Personalization => "LocalSearchService.Personalization",
        IndexId::ShortcutsApp => "LocalSearchService.ShortcutsApp",
    }
}

/// Records the metrics of one index. Clones share the same histograms and
/// clock, so that the callbacks can record too.
#[derive(Clone)]
pub struct Metrics {
    histogram_prefix: String,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
}

impl Metrics {
    /// Current wall-clock time, for latency that is measured in a callback.
    pub fn now(&self) -> Time {
        self.clock.now()
    }

    /// Current monotonic time, for latency that is measured in a search.
    pub fn now_ticks(&self) -> TimeTicks {
        self.clock.now_ticks()
    }

    fn record(&self, suffix: &str, sample: i64) {
        self.histograms
            .record(&format!("{}.{suffix}", self.histogram_prefix), sample);
    }

    /// Logs the number of documents, unless the index is empty.
    pub fn maybe_log_index_size(&self, index_size: u32) {
        if index_size != 0 {
            self.record("NumberDocuments", i64::from(index_size));
        }
    }

    fn record_latency(&self, suffix: &str, start_time: Time) {
        let time_diff = self.clock.now() - start_time;
        self.record(suffix, time_diff.in_millis());
    }

    /// The `AddOrUpdateCallbackWithTime` of C++: records latency and size, then
    /// runs `callback`.
    pub fn add_or_update_callback_with_time(
        &self,
        callback: AddOrUpdateCallback,
        start_time: Time,
        index_size: u32,
    ) {
        self.maybe_log_index_size(index_size);
        self.record_latency("AddOrUpdateLatency", start_time);
        callback();
    }

    /// The `DeleteCallbackWithTime` of C++.
    pub fn delete_callback_with_time(
        &self,
        callback: DeleteCallback,
        start_time: Time,
        num_deleted: u32,
        index_size: u32,
    ) {
        self.record_latency("DeleteLatency", start_time);
        self.maybe_log_index_size(index_size);
        callback(num_deleted);
    }

    /// The `UpdateDocumentsCallbackWithTime` of C++.
    pub fn update_documents_callback_with_time(
        &self,
        callback: UpdateDocumentsCallback,
        start_time: Time,
        num_deleted: u32,
        index_size: u32,
    ) {
        self.record_latency("UpdateDocumentsLatency", start_time);
        self.maybe_log_index_size(index_size);
        callback(num_deleted);
    }

    /// The `ClearIndexCallbackWithTime` of C++.
    pub fn clear_index_callback_with_time(&self, callback: ClearIndexCallback, start_time: Time) {
        self.record_latency("ClearIndexLatency", start_time);
        callback();
    }
}

/// The state and metrics shared by the index implementations.
pub struct IndexBase {
    pub index_id: IndexId,
    pub search_params: SearchParams,
    metrics: Metrics,
    reporter: Option<Box<dyn SearchMetricsReporter>>,
}

impl IndexBase {
    /// Records the backend of the index, as the C++ constructor does.
    pub fn new(
        index_id: IndexId,
        backend: Backend,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let histogram_prefix = index_id_based_histogram_prefix(index_id).to_owned();
        histograms.record(&format!("{histogram_prefix}.Backend"), backend as i64);
        IndexBase {
            index_id,
            search_params: SearchParams::default(),
            metrics: Metrics {
                histogram_prefix,
                histograms,
                clock,
            },
            reporter: None,
        }
    }

    pub fn metrics(&self) -> Metrics {
        self.metrics.clone()
    }

    /// Sets the reporter. C++ requires that no reporter is set yet, and here a
    /// second call replaces the first.
    pub fn set_reporter(&mut self, reporter: Box<dyn SearchMetricsReporter>) {
        self.reporter = Some(reporter);
    }

    /// The `SetSearchParams` of C++.
    pub fn set_search_params(&mut self, search_params: SearchParams) {
        self.search_params = search_params;
    }

    /// Logs one search: the reporter, the status, and for a successful search
    /// the number of results and the latency.
    pub fn maybe_log_search_results_stats(
        &self,
        status: ResponseStatus,
        num_results: usize,
        latency: TimeDelta,
    ) {
        if let Some(reporter) = &self.reporter {
            let metrics = self.metrics.clone();
            reporter.on_search_performed(
                self.index_id,
                Box::new(move || metrics.record("NumberSearchPerformedDone", 1)),
            );
        }

        self.metrics.record("ResponseStatus", status as i64);
        if status == ResponseStatus::Success {
            // Only a successful search logs the number of results and latency.
            self.metrics.record("NumberResults", num_results as i64);
            self.metrics.record("SearchLatency", latency.in_millis());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use std::cell::Cell;

    /// `SetReporter` that calls `done` straight away.
    struct ImmediateReporter {
        calls: Rc<Cell<u32>>,
    }

    impl SearchMetricsReporter for ImmediateReporter {
        fn on_search_performed(&self, _index_id: IndexId, done: Box<dyn FnOnce()>) {
            self.calls.set(self.calls.get() + 1);
            done();
        }
    }

    fn base(histograms: &Histograms) -> IndexBase {
        IndexBase::new(
            IndexId::CrosSettings,
            Backend::InvertedIndex,
            histograms.clone(),
            Rc::new(TestClock::default()),
        )
    }

    #[test]
    fn records_backend_and_status() {
        let histograms = Histograms::default();
        let index = base(&histograms);
        assert_eq!(
            histograms.samples("LocalSearchService.CrosSettings.Backend"),
            vec![Backend::InvertedIndex as i64]
        );

        index.maybe_log_search_results_stats(ResponseStatus::EmptyQuery, 0, TimeDelta::ZERO);
        assert_eq!(
            histograms.samples("LocalSearchService.CrosSettings.ResponseStatus"),
            vec![ResponseStatus::EmptyQuery as i64]
        );
        // A search that is not a success logs no number of results.
        assert_eq!(
            histograms.total("LocalSearchService.CrosSettings.NumberResults"),
            0
        );
    }

    #[test]
    fn successful_search_logs_results_and_reports() {
        let histograms = Histograms::default();
        let mut index = base(&histograms);
        let calls = Rc::new(Cell::new(0));
        index.set_reporter(Box::new(ImmediateReporter {
            calls: calls.clone(),
        }));

        index.maybe_log_search_results_stats(
            ResponseStatus::Success,
            3,
            TimeDelta::from_millis(12),
        );
        assert_eq!(calls.get(), 1);
        assert_eq!(
            histograms.samples("LocalSearchService.CrosSettings.NumberResults"),
            vec![3]
        );
        assert_eq!(
            histograms.samples("LocalSearchService.CrosSettings.SearchLatency"),
            vec![12]
        );
        assert_eq!(
            histograms.samples("LocalSearchService.CrosSettings.NumberSearchPerformedDone"),
            vec![1]
        );
    }

    #[test]
    fn index_size_is_logged_only_when_not_empty() {
        let histograms = Histograms::default();
        let index = base(&histograms);
        index.metrics().maybe_log_index_size(0);
        assert_eq!(
            histograms.total("LocalSearchService.CrosSettings.NumberDocuments"),
            0
        );
        index.metrics().maybe_log_index_size(7);
        assert_eq!(
            histograms.samples("LocalSearchService.CrosSettings.NumberDocuments"),
            vec![7]
        );
    }
}
