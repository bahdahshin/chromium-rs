// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/contextual_tasks/site_exclusion_detail.{h,cc}`.
//!
//! The counts of one check of the site exclusions, and the histograms that
//! they are recorded in.
//!
//! Differences from the C++: the histograms are written to a [`Histograms`]
//! value that the caller passes in. `UmaHistogramTimes` records milliseconds.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// `contextual_tasks::SiteExclusionDetail`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SiteExclusionDetail {
    pub tabs_checked: i32,
    pub tabs_filtered: i32,
    pub exclusions_checked: i32,
    pub duration: TimeDelta,
}

impl SiteExclusionDetail {
    /// `RecordActiveTabMetrics()`: records the check of the active tab.
    ///
    /// # Panics
    ///
    /// Panics if more than one tab was checked, as the C++ `CHECK_LE` does.
    pub fn record_active_tab_metrics(&self, histograms: &Histograms) {
        assert!(
            self.tabs_checked <= 1,
            "the active tab check covers one tab"
        );
        histograms.record(
            "ContextualTasks.Context.SiteExclusions.ActiveTab.ExclusionsChecked",
            i64::from(self.exclusions_checked),
        );
        histograms.record(
            "ContextualTasks.Context.SiteExclusions.ActiveTab.Filtered",
            i64::from(self.tabs_filtered == 1),
        );
    }

    /// `RecordAllTabsMetrics()`: records the check of all the tabs.
    pub fn record_all_tabs_metrics(&self, histograms: &Histograms) {
        histograms.record(
            "ContextualTasks.Context.SiteExclusions.AllTabs.CheckingDuration",
            self.duration.in_millis(),
        );
        histograms.record(
            "ContextualTasks.Context.SiteExclusions.AllTabs.TabsChecked",
            i64::from(self.tabs_checked),
        );
        histograms.record(
            "ContextualTasks.Context.SiteExclusions.AllTabs.TabsFiltered",
            i64::from(self.tabs_filtered),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_tab_records_exclusions_and_filtered_flag() {
        let histograms = Histograms::default();
        let detail = SiteExclusionDetail {
            tabs_checked: 1,
            tabs_filtered: 1,
            exclusions_checked: 7,
            duration: TimeDelta::from_millis(20),
        };

        detail.record_active_tab_metrics(&histograms);

        assert_eq!(
            histograms
                .samples("ContextualTasks.Context.SiteExclusions.ActiveTab.ExclusionsChecked"),
            vec![7]
        );
        assert_eq!(
            histograms.samples("ContextualTasks.Context.SiteExclusions.ActiveTab.Filtered"),
            vec![1]
        );
    }

    #[test]
    fn all_tabs_records_duration_in_milliseconds() {
        let histograms = Histograms::default();
        let detail = SiteExclusionDetail {
            tabs_checked: 3,
            tabs_filtered: 2,
            exclusions_checked: 0,
            duration: TimeDelta::from_millis(20),
        };

        detail.record_all_tabs_metrics(&histograms);

        assert_eq!(
            histograms.samples("ContextualTasks.Context.SiteExclusions.AllTabs.CheckingDuration"),
            vec![20]
        );
        assert_eq!(
            histograms.samples("ContextualTasks.Context.SiteExclusions.AllTabs.TabsChecked"),
            vec![3]
        );
        assert_eq!(
            histograms.samples("ContextualTasks.Context.SiteExclusions.AllTabs.TabsFiltered"),
            vec![2]
        );
    }

    #[test]
    #[should_panic(expected = "the active tab check covers one tab")]
    fn active_tab_rejects_more_than_one_tab() {
        let detail = SiteExclusionDetail {
            tabs_checked: 2,
            ..SiteExclusionDetail::default()
        };
        detail.record_active_tab_metrics(&Histograms::default());
    }
}
