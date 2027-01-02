// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/internal/background_service/model_stats.h`
//! and `model_stats.cc`.
//!
//! The `base::UmaHistogram*` calls go through [`ModelStatsMetrics`]. Its
//! default methods do nothing, and `Histograms` of `chromium-base` records the
//! samples for tests. The map of `LogEntries` is keyed by the `State` values
//! (`State as i32`), so that it is ordered like the C++ `std::map`.

use std::collections::BTreeMap;

use chromium_base::metrics::Histograms;
use components_download_s1::entry::State;

/// `stats::ModelAction`: the operations on the model database.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelAction {
    /// An attempt to initialize the model.
    Initialize = 0,
    /// An attempt to add an entry to the model.
    Add = 1,
    /// An attempt to update an entry in the model.
    Update = 2,
    /// An attempt to remove an entry from the model.
    Remove = 3,
}

impl ModelAction {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: ModelAction = ModelAction::Remove;
}

/// The histogram calls of the model statistics. The default methods record
/// nothing.
pub trait ModelStatsMetrics {
    /// `base::UmaHistogramEnumeration(name, sample)`.
    fn record_enumeration(&self, _name: &str, _sample: i64) {}

    /// `base::UmaHistogramCustomCounts(name, sample, min, max, bucket_count)`.
    fn record_custom_counts(
        &self,
        _name: &str,
        _sample: u32,
        _min: u32,
        _max: u32,
        _bucket_count: u32,
    ) {
    }
}

/// Records nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoMetrics;

impl ModelStatsMetrics for NoMetrics {}

impl ModelStatsMetrics for Histograms {
    fn record_enumeration(&self, name: &str, sample: i64) {
        self.record(name, sample);
    }

    fn record_custom_counts(
        &self,
        name: &str,
        sample: u32,
        _min: u32,
        _max: u32,
        _bucket_count: u32,
    ) {
        self.record(name, i64::from(sample));
    }
}

/// The states in the order of the C++ loop `NEW` to `COUNT`.
const ALL_STATES: [State; 5] = [
    State::New,
    State::Available,
    State::Active,
    State::Paused,
    State::Complete,
];

/// `EntryStateToHistogramSuffix`.
fn entry_state_to_histogram_suffix(state: State) -> &'static str {
    match state {
        State::New => "New",
        State::Available => "Available",
        State::Active => "Active",
        State::Paused => "Paused",
        State::Complete => "Complete",
    }
}

/// `LogDatabaseRecords`.
fn log_database_records(metrics: &dyn ModelStatsMetrics, state: State, record_count: u32) {
    let name = format!(
        "Download.Service.Db.Records.{}",
        entry_state_to_histogram_suffix(state)
    );
    metrics.record_custom_counts(&name, record_count, 1, 500, 50);
}

/// `stats::LogModelOperationResult`.
pub fn log_model_operation_result(
    metrics: &dyn ModelStatsMetrics,
    action: ModelAction,
    success: bool,
) {
    let name = if success {
        "Download.Service.Db.Operation.Success"
    } else {
        "Download.Service.Db.Operation.Failure"
    };
    metrics.record_enumeration(name, action as i64);
}

/// `stats::LogEntries`. `entries_count` maps each state (`State as i32`) to its
/// number of records. As with `operator[]` in C++, every state that is missing
/// is added with the count 0.
pub fn log_entries(metrics: &dyn ModelStatsMetrics, entries_count: &mut BTreeMap<i32, u32>) {
    // The sum wraps like the C++ `uint32_t` addition.
    let total_records = entries_count
        .values()
        .fold(0u32, |total, count| total.wrapping_add(*count));

    // Total number of records in the database.
    metrics.record_custom_counts("Download.Service.Db.Records", total_records, 1, 500, 50);

    // Number of records for each state.
    for state in ALL_STATES {
        let count = *entries_count.entry(state as i32).or_insert(0);
        log_database_records(metrics, state, count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(samples: &[(&str, &[i64])]) -> Histograms {
        let histograms = Histograms::default();
        for (name, values) in samples {
            for value in values.iter() {
                histograms.record(name, *value);
            }
        }
        histograms
    }

    #[test]
    fn operation_result_uses_success_or_failure_name() {
        let histograms = Histograms::default();
        log_model_operation_result(&histograms, ModelAction::Add, true);
        log_model_operation_result(&histograms, ModelAction::Remove, false);
        assert_eq!(
            histograms.samples("Download.Service.Db.Operation.Success"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("Download.Service.Db.Operation.Failure"),
            vec![3]
        );
    }

    #[test]
    fn model_action_values_match_the_cpp_enum() {
        assert_eq!(ModelAction::Initialize as i32, 0);
        assert_eq!(ModelAction::Add as i32, 1);
        assert_eq!(ModelAction::Update as i32, 2);
        assert_eq!(ModelAction::Remove as i32, 3);
        assert_eq!(ModelAction::MAX_VALUE, ModelAction::Remove);
    }

    #[test]
    fn log_entries_records_total_and_each_state() {
        let histograms = Histograms::default();
        let mut entries = BTreeMap::new();
        entries.insert(State::New as i32, 2);
        entries.insert(State::Complete as i32, 5);
        log_entries(&histograms, &mut entries);

        assert_eq!(histograms.samples("Download.Service.Db.Records"), vec![7]);
        assert_eq!(
            histograms.samples("Download.Service.Db.Records.New"),
            vec![2]
        );
        assert_eq!(
            histograms.samples("Download.Service.Db.Records.Available"),
            vec![0]
        );
        assert_eq!(
            histograms.samples("Download.Service.Db.Records.Active"),
            vec![0]
        );
        assert_eq!(
            histograms.samples("Download.Service.Db.Records.Paused"),
            vec![0]
        );
        assert_eq!(
            histograms.samples("Download.Service.Db.Records.Complete"),
            vec![5]
        );
        // Missing states were added, as operator[] does in C++.
        assert_eq!(entries.len(), 5);
        assert_eq!(entries.get(&(State::Available as i32)), Some(&0));
    }

    #[test]
    fn log_entries_with_no_records_records_zeros() {
        let histograms = Histograms::default();
        let mut entries = BTreeMap::new();
        log_entries(&histograms, &mut entries);
        assert_eq!(histograms.samples("Download.Service.Db.Records"), vec![0]);
        assert_eq!(histograms.total("Download.Service.Db.Records.New"), 1);
    }

    #[test]
    fn total_wraps_like_uint32() {
        let histograms = Histograms::default();
        let mut entries = BTreeMap::new();
        entries.insert(State::New as i32, u32::MAX);
        entries.insert(State::Active as i32, 2);
        log_entries(&histograms, &mut entries);
        assert_eq!(histograms.samples("Download.Service.Db.Records"), vec![1]);
    }

    #[test]
    fn no_metrics_records_nothing() {
        let mut entries = BTreeMap::new();
        log_entries(&NoMetrics, &mut entries);
        log_model_operation_result(&NoMetrics, ModelAction::Update, true);
        assert_eq!(entries.len(), 5);
    }

    #[test]
    fn suffixes_match_the_cpp_strings() {
        let histograms = counts(&[]);
        for state in ALL_STATES {
            log_database_records(&histograms, state, 1);
        }
        assert_eq!(histograms.total("Download.Service.Db.Records.Available"), 1);
        assert_eq!(histograms.total("Download.Service.Db.Records.Complete"), 1);
    }
}
