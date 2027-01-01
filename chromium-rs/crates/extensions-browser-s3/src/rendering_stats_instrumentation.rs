// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/debug/rendering_stats_instrumentation.{h,cc}`.
//!
//! The C++ class is shared between threads, but its methods take no lock and
//! the flag is read without one. The Rust version has no lock either: it is
//! owned by one thread and changed through `&mut self`.

use crate::rendering_stats::RenderingStats;

/// Records rendering stats into a private [`RenderingStats`] when recording
/// is turned on.
#[derive(Debug)]
pub struct RenderingStatsInstrumentation {
    impl_thread_rendering_stats: RenderingStats,
    record_rendering_stats: bool,
}

impl RenderingStatsInstrumentation {
    /// `Create`: recording is off at first.
    pub fn create() -> Self {
        Self {
            impl_thread_rendering_stats: RenderingStats::default(),
            record_rendering_stats: false,
        }
    }

    /// Returns a copy of the current impl thread rendering stats, and resets
    /// them.
    pub fn take_impl_thread_rendering_stats(&mut self) -> RenderingStats {
        std::mem::take(&mut self.impl_thread_rendering_stats)
    }

    pub fn record_rendering_stats(&self) -> bool {
        self.record_rendering_stats
    }

    pub fn set_record_rendering_stats(&mut self, record_rendering_stats: bool) {
        self.record_rendering_stats = record_rendering_stats;
    }

    pub fn add_visible_content_area(&mut self, area: i64) {
        if !self.record_rendering_stats {
            return;
        }
        self.impl_thread_rendering_stats.visible_content_area += area;
    }

    pub fn add_approximated_visible_content_area(&mut self, area: i64) {
        if !self.record_rendering_stats {
            return;
        }
        self.impl_thread_rendering_stats
            .approximated_visible_content_area += area;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_is_off_at_first() {
        let mut instrumentation = RenderingStatsInstrumentation::create();
        assert!(!instrumentation.record_rendering_stats());
        instrumentation.add_visible_content_area(10);
        instrumentation.add_approximated_visible_content_area(20);
        let stats = instrumentation.take_impl_thread_rendering_stats();
        assert_eq!(0, stats.visible_content_area);
        assert_eq!(0, stats.approximated_visible_content_area);
    }

    #[test]
    fn adds_accumulate_and_take_resets() {
        let mut instrumentation = RenderingStatsInstrumentation::create();
        instrumentation.set_record_rendering_stats(true);
        assert!(instrumentation.record_rendering_stats());
        instrumentation.add_visible_content_area(10);
        instrumentation.add_visible_content_area(5);
        instrumentation.add_approximated_visible_content_area(7);
        let stats = instrumentation.take_impl_thread_rendering_stats();
        assert_eq!(15, stats.visible_content_area);
        assert_eq!(7, stats.approximated_visible_content_area);
        let again = instrumentation.take_impl_thread_rendering_stats();
        assert_eq!(0, again.visible_content_area);
        assert_eq!(0, again.approximated_visible_content_area);
    }

    #[test]
    fn turning_recording_off_stops_the_adds() {
        let mut instrumentation = RenderingStatsInstrumentation::create();
        instrumentation.set_record_rendering_stats(true);
        instrumentation.add_visible_content_area(3);
        instrumentation.set_record_rendering_stats(false);
        instrumentation.add_visible_content_area(100);
        let stats = instrumentation.take_impl_thread_rendering_stats();
        assert_eq!(3, stats.visible_content_area);
    }
}
