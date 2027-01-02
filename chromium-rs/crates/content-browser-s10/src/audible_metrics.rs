// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/media/audible_metrics.{h,cc}`.
//!
//! `AudibleMetrics` keeps the set of audible web contents and records how many
//! were audible at once.
//!
//! A `WebContents` is identified by a `usize` key, which stands for the C++
//! pointer: only identity matters to the class. The UMA histograms are recorded
//! into the `Histograms` given to the constructor. The clock is a `Clock`, and
//! `set_clock_for_test` replaces the default one.

use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `Media.Audible.ConcurrentTabsWhenStarting`.
pub const CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM: &str =
    "Media.Audible.ConcurrentTabsWhenStarting";
/// `Media.Audible.MaxConcurrentTabsInSession`.
pub const MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM: &str =
    "Media.Audible.MaxConcurrentTabsInSession";
/// `Media.Audible.ConcurrentTabsTime`.
pub const CONCURRENT_TABS_TIME_HISTOGRAM: &str = "Media.Audible.ConcurrentTabsTime";

/// `AudibleMetrics::ExitConcurrentPlaybackContents`. This is used for recording
/// whether the audible tab that exited concurrent playback was the most recent.
/// It is used for recording a histogram so values should not be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitConcurrentPlaybackContents {
    MostRecent = 0,
    Older = 1,
}

impl ExitConcurrentPlaybackContents {
    /// `kMaxValue`, which is `kOlder`.
    pub const K_MAX_VALUE: Self = Self::Older;
}

/// `base::DefaultTickClock`: the clock of the process.
pub(crate) struct DefaultTickClock;

fn process_start() -> &'static std::time::Instant {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now)
}

impl Clock for DefaultTickClock {
    fn now(&self) -> chromium_base::time::Time {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        chromium_base::time::Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = process_start().elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        // Start at one second, so that no tick is null.
        TimeTicks::from_origin(TimeDelta::from_secs(1) + TimeDelta::from_micros(micros))
    }
}

/// `AudibleMetrics`.
pub struct AudibleMetrics {
    concurrent_web_contents_start_time: TimeTicks,
    max_concurrent_audible_web_contents_in_session: usize,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    /// Stores all the web contents that are currently audible. A web contents
    /// is added when it becomes audible and removed when it is no longer audible.
    audible_web_contents: BTreeSet<usize>,
}

impl AudibleMetrics {
    /// The constructor. Records into `histograms`, and reads the process clock.
    pub fn new(histograms: Histograms) -> Self {
        Self {
            concurrent_web_contents_start_time: TimeTicks::default(),
            max_concurrent_audible_web_contents_in_session: 0,
            clock: Rc::new(DefaultTickClock),
            histograms,
            audible_web_contents: BTreeSet::new(),
        }
    }

    /// `UpdateAudibleWebContentsState`: a web contents became audible or
    /// stopped being audible. Nothing changes if it was already in that state.
    pub fn update_audible_web_contents_state(&mut self, web_contents: usize, audible: bool) {
        let found = self.audible_web_contents.contains(&web_contents);
        if found == audible {
            return;
        }
        if audible {
            self.add_audible_web_contents(web_contents);
        } else {
            self.remove_audible_web_contents(web_contents);
        }
    }

    /// `WebContentsDestroyed`. The `recently_audible` flag is not used.
    pub fn web_contents_destroyed(&mut self, web_contents: usize, _recently_audible: bool) {
        if self.audible_web_contents.contains(&web_contents) {
            self.remove_audible_web_contents(web_contents);
        }
    }

    /// `SetClockForTest`.
    pub fn set_clock_for_test(&mut self, test_clock: Rc<dyn Clock>) {
        self.clock = test_clock;
    }

    /// `GetAudibleWebContentsSizeForTest`.
    pub fn get_audible_web_contents_size_for_test(&self) -> usize {
        self.audible_web_contents.len()
    }

    fn add_audible_web_contents(&mut self, web_contents: usize) {
        self.histograms.record(
            CONCURRENT_TABS_WHEN_STARTING_HISTOGRAM,
            i64::try_from(self.audible_web_contents.len()).unwrap_or(i64::MAX),
        );
        self.audible_web_contents.insert(web_contents);
        if self.audible_web_contents.len() > 1 && self.concurrent_web_contents_start_time.is_null()
        {
            self.concurrent_web_contents_start_time = self.clock.now_ticks();
        }
        if self.audible_web_contents.len() > self.max_concurrent_audible_web_contents_in_session {
            self.max_concurrent_audible_web_contents_in_session = self.audible_web_contents.len();
            self.histograms.record(
                MAX_CONCURRENT_TABS_IN_SESSION_HISTOGRAM,
                i64::try_from(self.max_concurrent_audible_web_contents_in_session)
                    .unwrap_or(i64::MAX),
            );
        }
    }

    fn remove_audible_web_contents(&mut self, web_contents: usize) {
        self.audible_web_contents.remove(&web_contents);
        if self.audible_web_contents.len() <= 1
            && !self.concurrent_web_contents_start_time.is_null()
        {
            let concurrent_total_time =
                self.clock.now_ticks() - self.concurrent_web_contents_start_time;
            self.concurrent_web_contents_start_time = TimeTicks::default();
            // UMA_HISTOGRAM_LONG_TIMES records milliseconds.
            self.histograms.record(
                CONCURRENT_TABS_TIME_HISTOGRAM,
                concurrent_total_time.in_millis(),
            );
        }
    }
}
