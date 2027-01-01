// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Memory footprint of tabs, recorded as `Memory.TabFootprint` UKM entries.
//! Port of `chrome/browser/metrics/tab_footprint_aggregator.{h,cc}`.
//!
//! The C++ records with the generated `ukm::builders::Memory_TabFootprint`
//! and `ukm::UkmRecorder`. Here the entry is recorded through the trait
//! `EntryRecorder`, which takes the event name and the metric names. The
//! names are the generated ones with dots for underscores: the event
//! `Memory.TabFootprint` and the metrics `MainFrameProcessPMF`,
//! `SubFrameProcessPMF.Total`, `SubFrameProcessPMF.Included`,
//! `SubFrameProcessPMF.Excluded` and `TabPMF`. `ukm.xml` is not in the tree.

use services_metrics_s1::ukm_source_id::{SourceId, INVALID_SOURCE_ID};
use std::collections::BTreeMap;

/// `base::ProcessId`: on Linux a process ID (`pid_t`).
pub type ProcessId = i32;

/// `base::kNullProcessId`.
pub const NULL_PROCESS_ID: ProcessId = 0;

/// Identifies a tab (`TabFootprintAggregator::PageId`).
pub type PageId = u64;

/// Name of the event, `ukm::builders::Memory_TabFootprint::kEntryName`.
pub const MEMORY_TAB_FOOTPRINT_EVENT: &str = "Memory.TabFootprint";

/// Metric names of the event.
pub const MAIN_FRAME_PROCESS_PMF: &str = "MainFrameProcessPMF";
pub const SUB_FRAME_PROCESS_PMF_TOTAL: &str = "SubFrameProcessPMF.Total";
pub const SUB_FRAME_PROCESS_PMF_INCLUDED: &str = "SubFrameProcessPMF.Included";
pub const SUB_FRAME_PROCESS_PMF_EXCLUDED: &str = "SubFrameProcessPMF.Excluded";
pub const TAB_PMF: &str = "TabPMF";

/// The part of `ukm::UkmRecorder` that the aggregator needs: it receives one
/// finished entry, with its event name and its metrics in the order of the
/// setter calls.
pub trait EntryRecorder {
    fn record_entry(&self, source_id: SourceId, event_name: &str, metrics: &[(&str, i64)]);
}

/// Stands in for `kInvalidAmount`, the largest `uint64_t`.
const INVALID_AMOUNT: u64 = u64::MAX;

/// Collects the memory of a tab from its frames, as `TabStats` does. The
/// getters give the values of one page.
#[derive(Clone, Copy, Debug)]
struct TabStats {
    main_frame_pmf: u64,
    sub_frame_pmf: u64,
    sub_frames_included: u64,
    sub_frames_excluded: u64,
}

impl Default for TabStats {
    fn default() -> Self {
        Self {
            main_frame_pmf: INVALID_AMOUNT,
            sub_frame_pmf: 0,
            sub_frames_included: 0,
            sub_frames_excluded: 0,
        }
    }
}

impl TabStats {
    fn get_main_frame_pmf(&self) -> u64 {
        self.main_frame_pmf
    }

    fn set_main_frame_pmf(&mut self, pmf_kb: u64) {
        self.main_frame_pmf = pmf_kb;
    }

    fn get_sub_frame_pmf(&self) -> u64 {
        self.sub_frame_pmf
    }

    fn add_sub_frame_pmf(&mut self, pmf_kb: u64) {
        self.sub_frame_pmf = self.sub_frame_pmf.wrapping_add(pmf_kb);
        self.sub_frames_included = self.sub_frames_included.wrapping_add(1);
    }

    fn ignore_sub_frame(&mut self) {
        self.sub_frames_excluded = self.sub_frames_excluded.wrapping_add(1);
    }

    fn get_sub_frames_included(&self) -> u64 {
        self.sub_frames_included
    }

    fn get_sub_frames_excluded(&self) -> u64 {
        self.sub_frames_excluded
    }

    /// The total of the tab, or `INVALID_AMOUNT` if a sub-frame was excluded or
    /// the main frame is unknown.
    fn get_tab_pmf(&self) -> u64 {
        if self.sub_frames_excluded != 0 {
            return INVALID_AMOUNT;
        }
        if self.main_frame_pmf == INVALID_AMOUNT {
            return INVALID_AMOUNT;
        }
        self.main_frame_pmf.wrapping_add(self.sub_frame_pmf)
    }
}

#[derive(Debug)]
struct PageState {
    main_frame_process: ProcessId,
    source_id: SourceId,
    processes: Vec<ProcessId>,
}

impl Default for PageState {
    fn default() -> Self {
        Self {
            main_frame_process: NULL_PROCESS_ID,
            source_id: INVALID_SOURCE_ID,
            processes: Vec::new(),
        }
    }
}

#[derive(Debug, Default)]
struct ProcessState {
    pmf_kb: u64,
    pages: Vec<PageId>,
}

/// Given information about which render processes host the main and sub-frames
/// of a page instance, produces `Memory.TabFootprint` records.
#[derive(Debug, Default)]
pub struct TabFootprintAggregator {
    /// Tracks per-tab main frame process, UKM SourceId, and hosting processes.
    pages: BTreeMap<PageId, PageState>,
    /// Tracks per-process private memory footprint (in KB) and hosted tabs.
    processes: BTreeMap<ProcessId, ProcessState>,
}

impl TabFootprintAggregator {
    /// `TabFootprintAggregator()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Tracks the process `pid` as the host of the main frame of the tab
    /// `page_id`. `pmf_kb` is the private memory footprint of the process. `sid`
    /// is the source ID of the tab's top-level navigation.
    pub fn associate_main_frame(
        &mut self,
        sid: SourceId,
        pid: ProcessId,
        page_id: PageId,
        pmf_kb: u64,
    ) {
        let page_state = self.pages.entry(page_id).or_default();
        debug_assert_eq!(
            page_state.main_frame_process, NULL_PROCESS_ID,
            "there shouldn't be more than one main frame per page."
        );
        page_state.main_frame_process = pid;
        self.associate_frame(sid, pid, page_id, pmf_kb);
    }

    /// Tracks the process `pid` as the host of one or more sub-frames of the tab
    /// `page_id`. `pmf_kb` is the private memory footprint of the process. `sid`
    /// is the source ID of the tab's top-level navigation.
    pub fn associate_sub_frame(
        &mut self,
        sid: SourceId,
        pid: ProcessId,
        page_id: PageId,
        pmf_kb: u64,
    ) {
        self.associate_frame(sid, pid, page_id, pmf_kb);
    }

    fn associate_frame(&mut self, sid: SourceId, pid: ProcessId, page_id: PageId, pmf_kb: u64) {
        let page_state = self.pages.entry(page_id).or_default();
        // If there was already a `SourceId` associated to the `PageId`, make sure
        // it's the same `SourceId` as `sid`. This guards against attempts to
        // associate more than one top-level-navigation to a single tab.
        if page_state.source_id == INVALID_SOURCE_ID {
            page_state.source_id = sid;
        } else {
            debug_assert_eq!(
                page_state.source_id, sid,
                "Can't associate multiple SourceIds to a single PageId."
            );
        }

        let process_state = self.processes.entry(pid).or_default();
        let pages = &mut process_state.pages;
        debug_assert!(
            !pages.contains(&page_id),
            "Can't duplicate associations between a process and a page."
        );
        if pages.is_empty() {
            process_state.pmf_kb = pmf_kb;
        }
        pages.push(page_id);

        let processes = &mut page_state.processes;
        debug_assert!(
            !processes.contains(&pid),
            "Can't duplicate associations between a page and a process."
        );
        processes.push(pid);
    }

    /// Serializes the current state as `Memory.TabFootprint` entries, which are
    /// recorded with `recorder`.
    pub fn record_pmfs(&self, recorder: &dyn EntryRecorder) {
        for (page_id, page_state) in &self.pages {
            // A collection of stats for that page's memory usage. If a component
            // of a tab's PMF is invalid, the whole tab's PMF is invalid.
            let mut stats = TabStats::default();
            for proc in &page_state.processes {
                // Every process of a page has a state: both are set together.
                let Some(process_state) = self.processes.get(proc) else {
                    continue;
                };
                if *proc == page_state.main_frame_process {
                    // Determine if the process hosting the main frame for
                    // `page_id` is only concerned with frames in that tab. If the
                    // process hosts frames from any other tab, the main frame
                    // process PMF can't be used.
                    if process_state.pages.len() == 1 {
                        debug_assert_eq!(
                            stats.get_main_frame_pmf(),
                            INVALID_AMOUNT,
                            "there can't be more than one process hosting a particular frame."
                        );
                        stats.set_main_frame_pmf(process_state.pmf_kb);
                    }
                } else if process_state.pages.len() == 1 {
                    // The sub-frame process PMF is viable iff `proc` is associated
                    // to `page_id` only.
                    // CHECK: a failed check panics.
                    assert_eq!(
                        process_state.pages.first(),
                        Some(page_id),
                        "a process hosting one page must host that page"
                    );
                    stats.add_sub_frame_pmf(process_state.pmf_kb);
                } else {
                    stats.ignore_sub_frame();
                }
            }

            // Note: fields of the event use MB while the accumulators use KB.
            let mut metrics: Vec<(&str, i64)> = Vec::new();
            // If the main frame process PMF has been marked invalid it is skipped.
            let main_frame_pmf = stats.get_main_frame_pmf();
            if main_frame_pmf != INVALID_AMOUNT {
                metrics.push((MAIN_FRAME_PROCESS_PMF, kb_to_mb(main_frame_pmf)));
            }
            metrics.push((
                SUB_FRAME_PROCESS_PMF_TOTAL,
                kb_to_mb(stats.get_sub_frame_pmf()),
            ));
            metrics.push((
                SUB_FRAME_PROCESS_PMF_INCLUDED,
                to_metric(stats.get_sub_frames_included()),
            ));
            metrics.push((
                SUB_FRAME_PROCESS_PMF_EXCLUDED,
                to_metric(stats.get_sub_frames_excluded()),
            ));
            // If the tab PMF has been marked invalid it is skipped.
            let tab_pmf = stats.get_tab_pmf();
            if tab_pmf != INVALID_AMOUNT {
                metrics.push((TAB_PMF, kb_to_mb(tab_pmf)));
            }
            recorder.record_entry(page_state.source_id, MEMORY_TAB_FOOTPRINT_EVENT, &metrics);
        }
    }
}

/// Converts KB to MB with the integer division of the C++.
fn kb_to_mb(kb: u64) -> i64 {
    to_metric(kb / 1024)
}

/// Converts a `uint64_t` to the `int64_t` of the metric. The C++ converts
/// implicitly, which keeps the bits, so this does too.
fn to_metric(value: u64) -> i64 {
    value as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const SOURCE_ID_1: SourceId = 1;
    const SOURCE_ID_2: SourceId = 2;
    const PROC_ID_1: ProcessId = 3;
    const PROC_ID_2: ProcessId = 4;
    const PROC_ID_3: ProcessId = 5;
    const PAGE_ID_1: PageId = 6;
    const PAGE_ID_2: PageId = 7;

    /// An entry of the test recorder: source, event name and metrics.
    type RecordedEntry = (SourceId, String, Vec<(String, i64)>);

    /// Collects the entries that are recorded, as `ukm::TestUkmRecorder` does.
    #[derive(Default)]
    struct TestRecorder {
        entries: RefCell<Vec<RecordedEntry>>,
    }

    impl EntryRecorder for TestRecorder {
        fn record_entry(&self, source_id: SourceId, event_name: &str, metrics: &[(&str, i64)]) {
            self.entries.borrow_mut().push((
                source_id,
                event_name.to_owned(),
                metrics
                    .iter()
                    .map(|(name, value)| ((*name).to_owned(), *value))
                    .collect(),
            ));
        }
    }

    impl TestRecorder {
        fn entries_count(&self) -> usize {
            self.entries.borrow().len()
        }

        /// The values of `metric_name` per source, as a multimap would give them
        /// sorted. Entries without the metric are left out.
        fn collect_results(&self, metric_name: &str) -> Vec<(SourceId, i64)> {
            let mut result: Vec<(SourceId, i64)> = self
                .entries
                .borrow()
                .iter()
                .filter(|(_, event, _)| event == MEMORY_TAB_FOOTPRINT_EVENT)
                .filter_map(|(source_id, _, metrics)| {
                    metrics
                        .iter()
                        .find(|(name, _)| name == metric_name)
                        .map(|(_, value)| (*source_id, *value))
                })
                .collect();
            result.sort();
            result
        }

        fn main_frame_results(&self) -> Vec<(SourceId, i64)> {
            self.collect_results(MAIN_FRAME_PROCESS_PMF)
        }

        fn sub_frame_total_results(&self) -> Vec<(SourceId, i64)> {
            self.collect_results(SUB_FRAME_PROCESS_PMF_TOTAL)
        }

        fn sub_frame_included_results(&self) -> Vec<(SourceId, i64)> {
            self.collect_results(SUB_FRAME_PROCESS_PMF_INCLUDED)
        }

        fn sub_frame_excluded_results(&self) -> Vec<(SourceId, i64)> {
            self.collect_results(SUB_FRAME_PROCESS_PMF_EXCLUDED)
        }

        fn tab_total_results(&self) -> Vec<(SourceId, i64)> {
            self.collect_results(TAB_PMF)
        }
    }

    /// Sorts the expected results, as `ResultMap` is ordered.
    fn map(mut pairs: Vec<(SourceId, i64)>) -> Vec<(SourceId, i64)> {
        pairs.sort();
        pairs
    }

    #[test]
    fn test_empty() {
        let empty = TabFootprintAggregator::new();
        let recorder = TestRecorder::default();
        // All renderers were excluded from analysis.
        empty.record_pmfs(&recorder);
        assert_eq!(0, recorder.entries_count());
        // With no calls to `associate_main_frame` or `associate_sub_frame`, no
        // UKM events exist.
        assert_eq!(Vec::<(SourceId, i64)>::new(), recorder.main_frame_results());
        assert_eq!(
            Vec::<(SourceId, i64)>::new(),
            recorder.sub_frame_total_results()
        );
        assert_eq!(
            Vec::<(SourceId, i64)>::new(),
            recorder.sub_frame_included_results()
        );
        assert_eq!(
            Vec::<(SourceId, i64)>::new(),
            recorder.sub_frame_excluded_results()
        );
        assert_eq!(Vec::<(SourceId, i64)>::new(), recorder.tab_total_results());
    }

    #[test]
    fn test_simple() {
        let mut accumulator = TabFootprintAggregator::new();
        // One page with a main frame renderer.
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_1, PAGE_ID_1, 11 * 1024);
        let recorder = TestRecorder::default();
        accumulator.record_pmfs(&recorder);
        assert_eq!(1, recorder.entries_count());
        assert_eq!(map(vec![(SOURCE_ID_1, 11)]), recorder.main_frame_results());
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0)]),
            recorder.sub_frame_total_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0)]),
            recorder.sub_frame_included_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0)]),
            recorder.sub_frame_excluded_results()
        );
        assert_eq!(map(vec![(SOURCE_ID_1, 11)]), recorder.tab_total_results());
    }

    #[test]
    fn test_sub_only() {
        let mut accumulator = TabFootprintAggregator::new();
        // One page with one sub-frame renderer. This does not happen in practice,
        // but the class supports it.
        accumulator.associate_sub_frame(SOURCE_ID_1, PROC_ID_1, PAGE_ID_1, 11 * 1024);
        let recorder = TestRecorder::default();
        accumulator.record_pmfs(&recorder);
        assert_eq!(1, recorder.entries_count());
        assert_eq!(Vec::<(SourceId, i64)>::new(), recorder.main_frame_results());
        assert_eq!(
            map(vec![(SOURCE_ID_1, 11)]),
            recorder.sub_frame_total_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 1)]),
            recorder.sub_frame_included_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0)]),
            recorder.sub_frame_excluded_results()
        );
        assert_eq!(Vec::<(SourceId, i64)>::new(), recorder.tab_total_results());
    }

    #[test]
    fn test_main_with_sub() {
        let mut accumulator = TabFootprintAggregator::new();
        // One page with a main frame and a sub-frame that a renderer co-hosts.
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_1, PAGE_ID_1, 11 * 1024);
        accumulator.associate_sub_frame(SOURCE_ID_1, PROC_ID_2, PAGE_ID_1, 22 * 1024);
        let recorder = TestRecorder::default();
        accumulator.record_pmfs(&recorder);
        assert_eq!(1, recorder.entries_count());
        assert_eq!(map(vec![(SOURCE_ID_1, 11)]), recorder.main_frame_results());
        assert_eq!(
            map(vec![(SOURCE_ID_1, 22)]),
            recorder.sub_frame_total_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 1)]),
            recorder.sub_frame_included_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0)]),
            recorder.sub_frame_excluded_results()
        );
        assert_eq!(map(vec![(SOURCE_ID_1, 33)]), recorder.tab_total_results());
    }

    #[test]
    fn test_two_pages() {
        let mut accumulator = TabFootprintAggregator::new();
        // Two pages with distinct URLs, and their main frames have their own
        // renderer process.
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_1, PAGE_ID_1, 11 * 1024);
        accumulator.associate_main_frame(SOURCE_ID_2, PROC_ID_2, PAGE_ID_2, 22 * 1024);
        let recorder = TestRecorder::default();
        accumulator.record_pmfs(&recorder);
        assert_eq!(2, recorder.entries_count());
        assert_eq!(
            map(vec![(SOURCE_ID_1, 11), (SOURCE_ID_2, 22)]),
            recorder.main_frame_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_2, 0)]),
            recorder.sub_frame_total_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_2, 0)]),
            recorder.sub_frame_included_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_2, 0)]),
            recorder.sub_frame_excluded_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 11), (SOURCE_ID_2, 22)]),
            recorder.tab_total_results()
        );
    }

    #[test]
    fn test_main_frame_overload() {
        let mut accumulator = TabFootprintAggregator::new();
        // Two pages with distinct URLs, but their main frames are co-hosted by
        // one renderer.
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_1, PAGE_ID_1, 11 * 1024);
        accumulator.associate_main_frame(SOURCE_ID_2, PROC_ID_1, PAGE_ID_2, 11 * 1024);
        // The records have an undefined main frame process PMF on purpose.
        let recorder = TestRecorder::default();
        accumulator.record_pmfs(&recorder);
        assert_eq!(2, recorder.entries_count());
        assert_eq!(Vec::<(SourceId, i64)>::new(), recorder.main_frame_results());
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_2, 0)]),
            recorder.sub_frame_total_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_2, 0)]),
            recorder.sub_frame_included_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_2, 0)]),
            recorder.sub_frame_excluded_results()
        );
        assert_eq!(Vec::<(SourceId, i64)>::new(), recorder.tab_total_results());
    }

    #[test]
    fn test_shared_subframe_renderer() {
        let mut accumulator = TabFootprintAggregator::new();
        // Two pages with distinct URLs and their own main frame hosts, but their
        // sub-frames are co-hosted in a third render process.
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_1, PAGE_ID_1, 11 * 1024);
        accumulator.associate_main_frame(SOURCE_ID_2, PROC_ID_2, PAGE_ID_2, 22 * 1024);
        accumulator.associate_sub_frame(SOURCE_ID_1, PROC_ID_3, PAGE_ID_1, 33 * 1024);
        accumulator.associate_sub_frame(SOURCE_ID_2, PROC_ID_3, PAGE_ID_2, 33 * 1024);
        let recorder = TestRecorder::default();
        accumulator.record_pmfs(&recorder);
        assert_eq!(2, recorder.entries_count());
        assert_eq!(
            map(vec![(SOURCE_ID_1, 11), (SOURCE_ID_2, 22)]),
            recorder.main_frame_results()
        );
        // The sub-frames are on separate pages but share a renderer process, so
        // their contribution to SubFrameProcessPMF.Total is skipped.
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_2, 0)]),
            recorder.sub_frame_total_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_2, 0)]),
            recorder.sub_frame_included_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 1), (SOURCE_ID_2, 1)]),
            recorder.sub_frame_excluded_results()
        );
        assert_eq!(Vec::<(SourceId, i64)>::new(), recorder.tab_total_results());
    }

    #[test]
    fn test_cohosted_duplicate_tabs() {
        let mut accumulator = TabFootprintAggregator::new();
        // Two pages with the same URL which share a render process.
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_1, PAGE_ID_1, 11 * 1024);
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_1, PAGE_ID_2, 11 * 1024);
        let recorder = TestRecorder::default();
        accumulator.record_pmfs(&recorder);
        assert_eq!(2, recorder.entries_count());
        assert_eq!(Vec::<(SourceId, i64)>::new(), recorder.main_frame_results());
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_1, 0)]),
            recorder.sub_frame_total_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_1, 0)]),
            recorder.sub_frame_included_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_1, 0)]),
            recorder.sub_frame_excluded_results()
        );
        assert_eq!(Vec::<(SourceId, i64)>::new(), recorder.tab_total_results());
    }

    #[test]
    fn test_duplicate_mainframe_tabs() {
        let mut accumulator = TabFootprintAggregator::new();
        // Two pages with the same URL but their own render process.
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_1, PAGE_ID_1, 11 * 1024);
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_2, PAGE_ID_2, 22 * 1024);
        let recorder = TestRecorder::default();
        accumulator.record_pmfs(&recorder);
        assert_eq!(2, recorder.entries_count());
        assert_eq!(
            map(vec![(SOURCE_ID_1, 11), (SOURCE_ID_1, 22)]),
            recorder.main_frame_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_1, 0)]),
            recorder.sub_frame_total_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_1, 0)]),
            recorder.sub_frame_included_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_1, 0)]),
            recorder.sub_frame_excluded_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 11), (SOURCE_ID_1, 22)]),
            recorder.tab_total_results()
        );
    }

    #[test]
    fn test_duplicate_tabs_shared_subframes() {
        let mut accumulator = TabFootprintAggregator::new();
        // Two pages with the same URL and their own main-frame render process, but
        // a third render process with sub-frames from each of the pages.
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_1, PAGE_ID_1, 11 * 1024);
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_2, PAGE_ID_2, 22 * 1024);
        accumulator.associate_sub_frame(SOURCE_ID_1, PROC_ID_3, PAGE_ID_1, 33 * 1024);
        accumulator.associate_sub_frame(SOURCE_ID_1, PROC_ID_3, PAGE_ID_2, 33 * 1024);
        let recorder = TestRecorder::default();
        accumulator.record_pmfs(&recorder);
        assert_eq!(2, recorder.entries_count());
        assert_eq!(
            map(vec![(SOURCE_ID_1, 11), (SOURCE_ID_1, 22)]),
            recorder.main_frame_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_1, 0)]),
            recorder.sub_frame_total_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 0), (SOURCE_ID_1, 0)]),
            recorder.sub_frame_included_results()
        );
        assert_eq!(
            map(vec![(SOURCE_ID_1, 1), (SOURCE_ID_1, 1)]),
            recorder.sub_frame_excluded_results()
        );
        assert_eq!(Vec::<(SourceId, i64)>::new(), recorder.tab_total_results());
    }

    #[test]
    fn event_and_metric_names() {
        let mut accumulator = TabFootprintAggregator::new();
        accumulator.associate_main_frame(SOURCE_ID_1, PROC_ID_1, PAGE_ID_1, 2048);
        let recorder = TestRecorder::default();
        accumulator.record_pmfs(&recorder);
        let entries = recorder.entries.borrow();
        assert_eq!(MEMORY_TAB_FOOTPRINT_EVENT, entries[0].1);
        assert_eq!(2, entries[0].2[0].1);
    }
}
