// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/platform/drm/gpu/page_flip_watchdog.h` and `.cc`: counts the
//! failed and successful page flips, and stops the process when the failures
//! do not stop.
//!
//! The C++ `CHECK`s and `LOG(FATAL)`s are panics here. The `base::OneShotTimer`
//! is a task of the [`TaskQueue`] that the watchdog is made with, and the
//! `UMA` histogram is recorded in the [`Histograms`] that the caller gives.
//! The C++ reads `ash::switches::IsRevenBranding()` from the global command
//! line, so the command line is a parameter here.

use std::rc::Rc;

use ash_constants_s1::ash_switches::is_reven_branding;
use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta};

/// `kWaitForModesetTimeout`: the longest wait for a new modeset attempt before
/// the GPU process is stopped.
pub const K_WAIT_FOR_MODESET_TIMEOUT: TimeDelta = TimeDelta::from_secs(15);

/// `kPageFlipWatcherHistorySize`: the number of page flip statuses kept.
pub const K_PAGE_FLIP_WATCHER_HISTORY_SIZE: usize = 80;

/// `kPlaneAssignmentFlakeThreshold`.
pub const K_PLANE_ASSIGNMENT_FLAKE_THRESHOLD: u32 = 3;

/// `kFlexPlaneAssignmentFlakeThreshold`.
pub const K_FLEX_PLANE_ASSIGNMENT_FLAKE_THRESHOLD: u32 = 10;

/// `kPlaneAssignmentMaximumFailures`.
pub const K_PLANE_ASSIGNMENT_MAXIMUM_FAILURES: u32 = 20;

/// The name of the histogram that the Flex devices record.
const FLEX_PAGE_FLIP_FLAKES_HISTOGRAM: &str = "Platform.FlexPageFlipFlakes2";

/// `base::RingBuffer<bool, kPageFlipWatcherHistorySize>`: the last `N` saved
/// values. Values are saved at the front, and read from the oldest.
struct PageFlipStatusTracker {
    buffer: [bool; K_PAGE_FLIP_WATCHER_HISTORY_SIZE],
    current_index: usize,
}

impl PageFlipStatusTracker {
    fn new() -> Self {
        PageFlipStatusTracker {
            buffer: [false; K_PAGE_FLIP_WATCHER_HISTORY_SIZE],
            current_index: 0,
        }
    }

    fn buffer_index(&self, n: usize) -> usize {
        self.current_index.wrapping_add(n) % K_PAGE_FLIP_WATCHER_HISTORY_SIZE
    }

    fn save_to_buffer(&mut self, value: bool) {
        let index = self.buffer_index(0);
        if let Some(slot) = self.buffer.get_mut(index) {
            *slot = value;
        }
        self.current_index = self.current_index.wrapping_add(1);
    }

    fn clear(&mut self) {
        self.current_index = 0;
    }

    /// The values that are filled, from the oldest to the newest, as
    /// `RingBuffer::Begin()` and the iterator visit them.
    fn oldest_first(&self) -> Vec<bool> {
        let first = K_PAGE_FLIP_WATCHER_HISTORY_SIZE.saturating_sub(self.current_index);
        (first..K_PAGE_FLIP_WATCHER_HISTORY_SIZE)
            .filter(|&n| self.buffer_index(n) < self.current_index)
            .filter_map(|n| self.buffer.get(self.buffer_index(n)).copied())
            .collect()
    }
}

/// `ui::PageFlipWatchdog`: tracks the failures and successes of the
/// interactions with DRM, and stops the process on an error that it cannot
/// recover from.
pub struct PageFlipWatchdog {
    queue: Rc<TaskQueue>,
    histograms: Histograms,
    // Used to crash the GPU process if a page flip commit fails and no new
    // modeset attempts come in.
    crash_gpu_timer: Option<TaskId>,
    page_flip_status_tracker: PageFlipStatusTracker,
    failed_page_flip_counter: i16,
    plane_assignment_flake_threshold: u32,
    is_flex: bool,
}

impl PageFlipWatchdog {
    /// Makes a watchdog whose timer runs on `queue`. The threshold for flakes
    /// depends on `command_line`, as `ash::switches::IsRevenBranding()` does.
    pub fn new(queue: Rc<TaskQueue>, histograms: Histograms, command_line: &CommandLine) -> Self {
        let is_flex = is_reven_branding(command_line);
        let plane_assignment_flake_threshold = if is_flex {
            K_FLEX_PLANE_ASSIGNMENT_FLAKE_THRESHOLD
        } else {
            K_PLANE_ASSIGNMENT_FLAKE_THRESHOLD
        };
        PageFlipWatchdog {
            queue,
            histograms,
            crash_gpu_timer: None,
            page_flip_status_tracker: PageFlipStatusTracker::new(),
            failed_page_flip_counter: 0,
            plane_assignment_flake_threshold,
            is_flex,
        }
    }

    /// Notifies the watchdog that a successful page flip submission has
    /// happened.
    pub fn on_successful_page_flip(&mut self) {
        self.page_flip_status_tracker.save_to_buffer(true);
    }

    /// Called when OzoneDRM cannot assign planes for a frame.
    ///
    /// # Panics
    ///
    /// Panics when the flakes or the failures of the last
    /// [`K_PAGE_FLIP_WATCHER_HISTORY_SIZE`] flips reach their thresholds.
    pub fn crash_on_failed_plane_assignment(&mut self) {
        self.page_flip_status_tracker.save_to_buffer(false);
        self.failed_page_flip_counter = self.failed_page_flip_counter.wrapping_add(1);

        // Wait until the log of recent page flips is full to avoid crashing too
        // early.
        if self.page_flip_status_tracker.current_index < K_PAGE_FLIP_WATCHER_HISTORY_SIZE {
            return;
        }

        let mut last_page_flip_status = true;
        let mut flakes: u32 = 0;
        let mut failures: u32 = 0;
        for page_flip_status in self.page_flip_status_tracker.oldest_first() {
            if page_flip_status && !last_page_flip_status {
                flakes += 1;
            }
            if !page_flip_status {
                failures += 1;
            }
            last_page_flip_status = page_flip_status;
        }

        // Metric to find good threshold for Flex device.
        if self.is_flex {
            self.histograms
                .record(FLEX_PAGE_FLIP_FLAKES_HISTOGRAM, i64::from(flakes));
        }

        if flakes >= self.plane_assignment_flake_threshold {
            panic!(
                "Plane assignment has flaked {} times, but the threshold is {}. \
                 Crashing the GPU process.",
                flakes, self.plane_assignment_flake_threshold
            );
        }
        if failures >= K_PLANE_ASSIGNMENT_MAXIMUM_FAILURES {
            panic!(
                "Plane assignment has failed {}/{} times, but the threshold is {}. \
                 Crashing the GPU process.",
                failures, K_PAGE_FLIP_WATCHER_HISTORY_SIZE, K_PLANE_ASSIGNMENT_MAXIMUM_FAILURES
            );
        }
    }

    /// Called when an actual DRM commit failed. This starts the crash timer.
    pub fn arm_for_failed_commit(&mut self) {
        self.page_flip_status_tracker.save_to_buffer(false);
        self.failed_page_flip_counter = self.failed_page_flip_counter.wrapping_add(1);
        self.start_crash_gpu_timer();
    }

    /// Resets the crash timer, and the counts of failures.
    pub fn disarm(&mut self) {
        self.failed_page_flip_counter = 0;
        self.page_flip_status_tracker.clear();
        if self.is_crash_timer_running() {
            if let Some(id) = self.crash_gpu_timer.take() {
                self.queue.cancel(id);
            }
        }
    }

    fn is_crash_timer_running(&self) -> bool {
        self.crash_gpu_timer
            .is_some_and(|id| self.queue.is_pending(id))
    }

    fn start_crash_gpu_timer(&mut self) {
        if self.is_crash_timer_running() {
            return;
        }
        assert!(
            self.failed_page_flip_counter >= 1,
            "the crash timer starts after a failed page flip"
        );
        self.crash_gpu_timer = Some(self.queue.post_delayed(K_WAIT_FOR_MODESET_TIMEOUT, || {
            panic!(
                "Failed to modeset within {} s of the first page flip failure. \
                 Crashing GPU process.",
                K_WAIT_FOR_MODESET_TIMEOUT.in_secs_f64()
            );
        }));
    }

    /// The time at which the crash timer is set to fire, if it runs. It is
    /// the current time plus the wait.
    pub fn crash_timer_desired_run_time(&self) -> Option<chromium_base::time::TimeTicks> {
        if !self.is_crash_timer_running() {
            return None;
        }
        Some(self.queue.now_ticks() + K_WAIT_FOR_MODESET_TIMEOUT)
    }
}

impl Drop for PageFlipWatchdog {
    fn drop(&mut self) {
        // As the destructor of `base::OneShotTimer` does, a pending timer is
        // stopped.
        if let Some(id) = self.crash_gpu_timer.take() {
            self.queue.cancel(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    fn watchdog(queue: &Rc<TaskQueue>, histograms: &Histograms) -> PageFlipWatchdog {
        PageFlipWatchdog::new(
            queue.clone(),
            histograms.clone(),
            &CommandLine::from_argv(["chrome"]),
        )
    }

    #[test]
    fn flex_threshold_comes_from_the_command_line() {
        let queue = Rc::new(TaskQueue::default());
        let histograms = Histograms::default();
        let flex = PageFlipWatchdog::new(
            queue.clone(),
            histograms.clone(),
            &CommandLine::from_argv(["chrome", "--reven-branding"]),
        );
        assert_eq!(
            K_FLEX_PLANE_ASSIGNMENT_FLAKE_THRESHOLD,
            flex.plane_assignment_flake_threshold
        );
        let plain = watchdog(&queue, &histograms);
        assert_eq!(
            K_PLANE_ASSIGNMENT_FLAKE_THRESHOLD,
            plain.plane_assignment_flake_threshold
        );
    }

    #[test]
    fn a_failed_commit_starts_the_timer_and_disarm_stops_it() {
        let queue = Rc::new(TaskQueue::default());
        let mut dog = watchdog(&queue, &Histograms::default());
        assert!(dog.crash_timer_desired_run_time().is_none());
        dog.arm_for_failed_commit();
        assert!(dog.crash_timer_desired_run_time().is_some());
        assert_eq!(1, queue.pending_count());
        dog.on_successful_page_flip();
        dog.disarm();
        assert!(dog.crash_timer_desired_run_time().is_none());
        assert_eq!(0, queue.pending_count());
    }

    #[test]
    fn the_timer_is_still_pending_before_the_timeout() {
        let queue = Rc::new(TaskQueue::default());
        let mut dog = watchdog(&queue, &Histograms::default());
        dog.arm_for_failed_commit();
        queue.fast_forward_by(TimeDelta::from_secs(14));
        assert!(dog.is_crash_timer_running());
        assert_eq!(1, queue.pending_count());
    }

    #[test]
    #[should_panic(expected = "Failed to modeset")]
    fn the_timer_panics_when_it_fires() {
        let queue = Rc::new(TaskQueue::default());
        let mut dog = watchdog(&queue, &Histograms::default());
        dog.arm_for_failed_commit();
        queue.fast_forward_by(K_WAIT_FOR_MODESET_TIMEOUT);
    }

    #[test]
    fn ring_buffer_reads_oldest_first_once_full() {
        let mut tracker = PageFlipStatusTracker::new();
        for i in 0..(K_PAGE_FLIP_WATCHER_HISTORY_SIZE + 2) {
            tracker.save_to_buffer(i % 2 == 0);
        }
        let values = tracker.oldest_first();
        assert_eq!(K_PAGE_FLIP_WATCHER_HISTORY_SIZE, values.len());
        // The two oldest saves were overwritten; the next one is the third.
        assert!(values[0]);
        assert!(!values[1]);
        assert!(!values[K_PAGE_FLIP_WATCHER_HISTORY_SIZE - 1]);
        tracker.clear();
        assert!(tracker.oldest_first().is_empty());
    }

    #[test]
    fn one_failure_in_a_full_history_does_not_crash() {
        let queue = Rc::new(TaskQueue::default());
        let mut dog = watchdog(&queue, &Histograms::default());
        for _ in 0..K_PAGE_FLIP_WATCHER_HISTORY_SIZE {
            dog.on_successful_page_flip();
        }
        dog.crash_on_failed_plane_assignment();
        assert_eq!(1, dog.failed_page_flip_counter);
    }

    #[test]
    #[should_panic(expected = "has flaked 3 times")]
    fn flakes_reach_the_threshold() {
        let queue = Rc::new(TaskQueue::default());
        let mut dog = watchdog(&queue, &Histograms::default());
        for _ in 0..K_PAGE_FLIP_WATCHER_HISTORY_SIZE {
            dog.on_successful_page_flip();
        }
        // F S F S F S F: the window has three successes right after a failure.
        for _ in 0..3 {
            dog.crash_on_failed_plane_assignment();
            dog.on_successful_page_flip();
        }
        dog.crash_on_failed_plane_assignment();
    }

    #[test]
    #[should_panic(expected = "has failed 20/80 times")]
    fn failures_reach_the_maximum() {
        let queue = Rc::new(TaskQueue::default());
        let mut dog = watchdog(&queue, &Histograms::default());
        for _ in 0..K_PAGE_FLIP_WATCHER_HISTORY_SIZE {
            dog.on_successful_page_flip();
        }
        for _ in 0..K_PLANE_ASSIGNMENT_MAXIMUM_FAILURES {
            dog.crash_on_failed_plane_assignment();
        }
    }
}
