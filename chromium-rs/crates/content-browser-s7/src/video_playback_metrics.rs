// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/media/video_playback_metrics.{h,cc}`.
//!
//! The C++ class keeps a `base::LiveTicks` for the start of the interval. The
//! Rust port takes the monotonic time from a [`Clock`] that the owner supplies,
//! and keeps `None` where the C++ value is null. The clock must not count time
//! while the system is suspended, as `LiveTicks` does.

use std::array;
use std::collections::BTreeMap;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use content_public_s3::web_contents::UniqueToken;

/// Exclusive upper bound for the concurrent video count histogram: exact
/// buckets 1..9, with 10+ captured in the overflow bucket (bucket 0 unused).
const MAX_TRACKED_VIDEOS: usize = 10;

/// Name of the `Media.Video.PlayingSecondsByConcurrentCount` histogram.
const PLAYING_SECONDS_BY_CONCURRENT_COUNT: &str = "Media.Video.PlayingSecondsByConcurrentCount";

/// `content::VideoPlaybackMetrics`: tracks the browser-wide playing video
/// streams across WebContents and records the seconds spent at each count.
///
/// The seconds are recorded in `histograms` by the caller, as in
/// `Media.Video.PlayingSecondsByConcurrentCount`: one sample per whole second,
/// with the bucket (1 to 10) as its value.
#[derive(Debug)]
pub struct VideoPlaybackMetrics<C: Clock> {
    clock: C,
    /// Only stores WebContents with `playing_video_count > 0`.
    active_web_contents: BTreeMap<UniqueToken, usize>,
    /// Cached sum of `active_web_contents`.
    current_total: usize,
    /// Start of the current non-zero count interval. `None` when the total is
    /// 0.
    count_start_time: Option<TimeTicks>,
    /// Sub-second remainders indexed by bucket 1..=MAX_TRACKED_VIDEOS (0
    /// unused).
    count_time_remainders: [TimeDelta; MAX_TRACKED_VIDEOS + 1],
}

impl<C: Clock> VideoPlaybackMetrics<C> {
    /// `VideoPlaybackMetrics()`, with the clock that gives the ticks.
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            active_web_contents: BTreeMap::new(),
            current_total: 0,
            count_start_time: None,
            count_time_remainders: array::from_fn(|_| TimeDelta::default()),
        }
    }

    /// `UpdateWebContentsState`. Updates the playing video count for
    /// `web_contents_token`, and records any elapsed seconds for the prior
    /// aggregate count. Callers must clear with 0 before the WebContents is
    /// destroyed.
    pub fn update_web_contents_state(
        &mut self,
        histograms: &Histograms,
        web_contents_token: &UniqueToken,
        playing_video_count: usize,
    ) {
        if playing_video_count == 0 {
            if self
                .active_web_contents
                .remove(web_contents_token)
                .is_none()
            {
                return;
            }
        } else if let Some(count) = self.active_web_contents.get_mut(web_contents_token) {
            if *count == playing_video_count {
                return;
            }
            *count = playing_video_count;
        } else {
            self.active_web_contents
                .insert(*web_contents_token, playing_video_count);
        }
        self.recompute_and_record(histograms);
    }

    /// `current_total_for_testing`: the aggregate playing video count.
    pub fn current_total_for_testing(&self) -> usize {
        self.current_total
    }

    /// `RecomputeAndRecord`. Recomputes the aggregate count across the active
    /// tabs, and records the elapsed seconds for the previous count if the
    /// total changed.
    fn recompute_and_record(&mut self, histograms: &Histograms) {
        let new_total: usize = self.active_web_contents.values().sum();
        if new_total == self.current_total {
            return;
        }

        let now = self.clock.now_ticks();
        if let Some(start) = self.count_start_time {
            if self.current_total > 0 {
                let bucket = self.current_total.min(MAX_TRACKED_VIDEOS);
                // `bucket` is at most MAX_TRACKED_VIDEOS, the last index.
                if let Some(remainder) = self.count_time_remainders.get_mut(bucket) {
                    *remainder += now - start;
                    let total_seconds = remainder.in_secs();
                    if total_seconds > 0 {
                        *remainder -= TimeDelta::from_secs(total_seconds);
                        let count = i32::try_from(total_seconds).unwrap_or(i32::MAX);
                        let sample = i64::try_from(bucket).unwrap_or(i64::MAX);
                        for _ in 0..count {
                            histograms.record(PLAYING_SECONDS_BY_CONCURRENT_COUNT, sample);
                        }
                    }
                }
            }
        }

        self.count_start_time = if new_total > 0 { Some(now) } else { None };
        self.current_total = new_total;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    const PLAYING: &str = PLAYING_SECONDS_BY_CONCURRENT_COUNT;

    fn token(n: u64) -> UniqueToken {
        UniqueToken { high: 1, low: n }
    }

    fn new_metrics() -> (TestClock, VideoPlaybackMetrics<TestClock>, Histograms) {
        let clock = TestClock::default();
        (
            clock.clone(),
            VideoPlaybackMetrics::new(clock),
            Histograms::default(),
        )
    }

    #[test]
    fn records_seconds_across_single_and_concurrent_tabs() {
        let (clock, mut metrics, histograms) = new_metrics();
        let wc1 = token(1);
        let wc2 = token(2);
        let unknown_wc = token(3);

        // Clearing an untracked WebContents is a no-op.
        metrics.update_web_contents_state(&histograms, &unknown_wc, 0);
        assert_eq!(metrics.current_total_for_testing(), 0);

        // One video playing for 10s, with a duplicate push in the middle.
        metrics.update_web_contents_state(&histograms, &wc1, 1);
        clock.advance(TimeDelta::from_secs(4));
        metrics.update_web_contents_state(&histograms, &wc1, 1);
        clock.advance(TimeDelta::from_secs(6));

        // A second video on wc1 (total 2) for 7s, then wc2 adds a third video
        // (total 3) for 3s, then wc1 drops to 1 (total 2) for 5s.
        metrics.update_web_contents_state(&histograms, &wc1, 2);
        clock.advance(TimeDelta::from_secs(7));
        metrics.update_web_contents_state(&histograms, &wc2, 1);
        clock.advance(TimeDelta::from_secs(3));
        metrics.update_web_contents_state(&histograms, &wc1, 1);
        clock.advance(TimeDelta::from_secs(5));

        // Stop both tabs to flush all remaining time.
        metrics.update_web_contents_state(&histograms, &wc2, 0);
        metrics.update_web_contents_state(&histograms, &wc1, 0);
        assert_eq!(metrics.current_total_for_testing(), 0);

        assert_eq!(histograms.count(PLAYING, 1), 10);
        assert_eq!(histograms.count(PLAYING, 2), 12);
        assert_eq!(histograms.count(PLAYING, 3), 3);
        assert_eq!(histograms.total(PLAYING), 25);
    }

    #[test]
    fn carries_sub_second_remainders_and_clamps_overflow_bucket() {
        let (clock, mut metrics, histograms) = new_metrics();
        let wc1 = token(1);
        let wc2 = token(2);

        // 3 videos for 2.6s: records 2s in bucket 3 and keeps 0.6s.
        metrics.update_web_contents_state(&histograms, &wc1, 3);
        clock.advance(TimeDelta::from_millis(2600));

        // 9 videos for 2s: lands in exact bucket 9, not in overflow bucket 10.
        metrics.update_web_contents_state(&histograms, &wc2, 6);
        clock.advance(TimeDelta::from_secs(2));

        // 10 videos for 3s, then 12 videos for 4s: both clamp into bucket 10.
        metrics.update_web_contents_state(&histograms, &wc2, 7);
        clock.advance(TimeDelta::from_secs(3));
        metrics.update_web_contents_state(&histograms, &wc2, 9);
        clock.advance(TimeDelta::from_secs(4));

        // Back to 3 videos for 0.6s: with the 0.6s remainder this adds 1s to
        // bucket 3, for a total of 3s.
        metrics.update_web_contents_state(&histograms, &wc2, 0);
        clock.advance(TimeDelta::from_millis(600));
        metrics.update_web_contents_state(&histograms, &wc1, 0);

        assert_eq!(histograms.count(PLAYING, 3), 3);
        assert_eq!(histograms.count(PLAYING, 9), 2);
        assert_eq!(histograms.count(PLAYING, 10), 7);
        assert_eq!(histograms.total(PLAYING), 12);
    }

    #[test]
    fn excludes_suspended_time() {
        // The clock does not count suspended time, as LiveTicks does. The
        // suspension therefore does not move the clock.
        let (clock, mut metrics, histograms) = new_metrics();
        let wc1 = token(1);
        metrics.update_web_contents_state(&histograms, &wc1, 2);
        clock.advance(TimeDelta::from_secs(4));
        clock.advance(TimeDelta::from_secs(1));
        metrics.update_web_contents_state(&histograms, &wc1, 0);

        assert_eq!(histograms.count(PLAYING, 2), 5);
        assert_eq!(histograms.total(PLAYING), 5);
    }
}
