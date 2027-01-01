// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/task_manager/task_manager_metrics_recorder.{h,cc}`.
//!
//! The histograms are recorded in `Histograms`, so that a caller and the
//! tests can read them. Times are recorded in milliseconds, as
//! `UmaHistogramLongTimes100` does.

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};

/// `kTimeToEndProcessHistogram`. `%s` is the ordinal of the end process event.
pub const TIME_TO_END_PROCESS_HISTOGRAM: &str = "TaskManager.%sProcessEnded.ElapsedTime";
/// `kClosedElapsedTimeHistogram`.
pub const CLOSED_ELAPSED_TIME_HISTOGRAM: &str = "TaskManager.Closed.ElapsedTime";
/// `kClosedTabElapsedTimeHistogram`. `%s` is the category name.
pub const CLOSED_TAB_ELAPSED_TIME_HISTOGRAM: &str = "TaskManager.Closed.%s.ElapsedTime";
/// `kStartActionHistogram`.
pub const START_ACTION_HISTOGRAM: &str = "TaskManager.Opened";

/// `task_manager::StartAction`, with the values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum StartAction {
    Other = 0,
    ContextMenu = 1,
    MoreTools = 2,
    Shortcut = 3,
    MainMenu = 4,
}

impl StartAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: StartAction = StartAction::MainMenu;
}

/// `task_manager::CategoryRecord`, with the values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CategoryRecord {
    Other = 0,
    TabsAndExtensions = 1,
    Browser = 2,
    System = 3,
    All = 4,
}

impl CategoryRecord {
    /// `kMaxValue`.
    pub const MAX_VALUE: CategoryRecord = CategoryRecord::All;
}

/// `RecordNewOpenEvent()`. `StartAction::Other` is not recorded.
pub fn record_new_open_event(histograms: &Histograms, action: StartAction) {
    if action == StartAction::Other {
        return;
    }
    histograms.record(START_ACTION_HISTOGRAM, action as i64);
}

/// `RecordCloseEvent()`.
pub fn record_close_event(histograms: &Histograms, start_time: TimeTicks, end_time: TimeTicks) {
    histograms.record(
        CLOSED_ELAPSED_TIME_HISTOGRAM,
        (end_time - start_time).in_millis(),
    );
}

/// `RecordTabSwitchEvent()`.
pub fn record_tab_switch_event(
    histograms: &Histograms,
    record: CategoryRecord,
    elapsed_time: TimeDelta,
) {
    const CATEGORY_TO_STRING: [&str; 5] =
        ["Other", "TabsAndExtensions", "Browser", "System", "All"];
    let category = match record {
        CategoryRecord::Other => CATEGORY_TO_STRING[0],
        CategoryRecord::TabsAndExtensions => CATEGORY_TO_STRING[1],
        CategoryRecord::Browser => CATEGORY_TO_STRING[2],
        CategoryRecord::System => CATEGORY_TO_STRING[3],
        CategoryRecord::All => CATEGORY_TO_STRING[4],
    };
    let histogram_name = CLOSED_TAB_ELAPSED_TIME_HISTOGRAM.replacen("%s", category, 1);
    histograms.record(&histogram_name, elapsed_time.in_millis());
}

/// `RecordEndProcessEvent()`. Only the first five end process events of a
/// task manager session are recorded: `end_process_count` is 1 to 5.
pub fn record_end_process_event(
    histograms: &Histograms,
    start_time: TimeTicks,
    end_time: TimeTicks,
    end_process_count: usize,
) {
    const END_PROCESS_COUNT_TO_STRING: [&str; 5] = ["First", "Second", "Third", "Fourth", "Fifth"];
    if end_process_count == 0 || end_process_count > END_PROCESS_COUNT_TO_STRING.len() {
        return;
    }
    let ordinal = END_PROCESS_COUNT_TO_STRING
        .get(end_process_count - 1)
        .copied()
        .unwrap_or("");
    let histogram_name = TIME_TO_END_PROCESS_HISTOGRAM.replacen("%s", ordinal, 1);
    histograms.record(&histogram_name, (end_time - start_time).in_millis());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(n: i64) -> TimeDelta {
        TimeDelta::from_secs(n)
    }

    /// `GetTotalCountForPrefix("TaskManager.") == 0`: no histogram of the
    /// "TaskManager." family has a sample. `Histograms` has no prefix query, so
    /// every name that this module can record is checked.
    fn assert_no_task_manager_samples(histograms: &Histograms) {
        let mut names: Vec<String> = vec![
            START_ACTION_HISTOGRAM.to_string(),
            CLOSED_ELAPSED_TIME_HISTOGRAM.to_string(),
        ];
        for category in ["Other", "TabsAndExtensions", "Browser", "System", "All"] {
            names.push(CLOSED_TAB_ELAPSED_TIME_HISTOGRAM.replacen("%s", category, 1));
        }
        for ordinal in ["First", "Second", "Third", "Fourth", "Fifth"] {
            names.push(TIME_TO_END_PROCESS_HISTOGRAM.replacen("%s", ordinal, 1));
        }
        for name in names {
            assert_eq!(histograms.total(&name), 0, "{name}");
        }
    }

    #[test]
    fn record_open_event_other_is_no_op() {
        let histograms = Histograms::default();
        record_new_open_event(&histograms, StartAction::Other);
        assert_eq!(histograms.total(START_ACTION_HISTOGRAM), 0);
    }

    #[test]
    fn record_open_event_records_each_action() {
        let actions = [
            StartAction::ContextMenu,
            StartAction::MoreTools,
            StartAction::Shortcut,
            StartAction::MainMenu,
        ];
        for action in actions {
            let histograms = Histograms::default();
            record_new_open_event(&histograms, action);
            assert_eq!(histograms.count(START_ACTION_HISTOGRAM, action as i64), 1);
        }
    }

    #[test]
    fn record_close_event() {
        let histograms = Histograms::default();
        let start = TimeTicks::default();
        let end = start + seconds(5);
        super::record_close_event(&histograms, start, end);
        assert_eq!(
            histograms.samples(CLOSED_ELAPSED_TIME_HISTOGRAM),
            vec![5000]
        );
    }

    #[test]
    fn record_tab_switch_event_records_one_sample_per_category() {
        let categories = [
            (CategoryRecord::Other, "Other"),
            (CategoryRecord::TabsAndExtensions, "TabsAndExtensions"),
            (CategoryRecord::Browser, "Browser"),
            (CategoryRecord::System, "System"),
            (CategoryRecord::All, "All"),
        ];
        for (category, name) in categories {
            let histograms = Histograms::default();
            record_tab_switch_event(&histograms, category, seconds(1));
            let histogram = CLOSED_TAB_ELAPSED_TIME_HISTOGRAM.replacen("%s", name, 1);
            assert_eq!(histograms.total(&histogram), 1, "{histogram}");
        }
    }

    #[test]
    fn tab_switch_histogram_names() {
        let histograms = Histograms::default();
        record_tab_switch_event(&histograms, CategoryRecord::Other, seconds(1));
        record_tab_switch_event(&histograms, CategoryRecord::TabsAndExtensions, seconds(1));
        record_tab_switch_event(&histograms, CategoryRecord::Browser, seconds(1));
        record_tab_switch_event(&histograms, CategoryRecord::System, seconds(1));
        record_tab_switch_event(&histograms, CategoryRecord::All, seconds(1));
        for name in [
            "TaskManager.Closed.Other.ElapsedTime",
            "TaskManager.Closed.TabsAndExtensions.ElapsedTime",
            "TaskManager.Closed.Browser.ElapsedTime",
            "TaskManager.Closed.System.ElapsedTime",
            "TaskManager.Closed.All.ElapsedTime",
        ] {
            assert_eq!(histograms.total(name), 1, "{name}");
        }
    }

    #[test]
    fn record_end_process_event_maps_count_to_ordinal() {
        let cases = [
            (1, "First"),
            (2, "Second"),
            (3, "Third"),
            (4, "Fourth"),
            (5, "Fifth"),
        ];
        for (count, ordinal) in cases {
            let histograms = Histograms::default();
            let start = TimeTicks::default();
            record_end_process_event(&histograms, start, start + seconds(1), count);
            let name = TIME_TO_END_PROCESS_HISTOGRAM.replacen("%s", ordinal, 1);
            assert_eq!(histograms.total(&name), 1, "{name}");
        }
    }

    #[test]
    fn record_end_process_zero_is_no_op() {
        let histograms = Histograms::default();
        let start = TimeTicks::default();
        record_end_process_event(&histograms, start, start + seconds(1), 0);
        assert_no_task_manager_samples(&histograms);
    }

    #[test]
    fn record_end_process_sixth_is_no_op() {
        let histograms = Histograms::default();
        let start = TimeTicks::default();
        record_end_process_event(&histograms, start, start + seconds(1), 6);
        assert_no_task_manager_samples(&histograms);
    }
}
