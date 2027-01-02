// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/ime/ash/typing_session_manager.{h,cc}`.
//!
//! The C++ keeps a raw pointer to the clock, and the caller owns it. Here the
//! manager borrows the clock for its lifetime. Histograms are recorded into
//! the `Histograms` that the caller passes.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use std::sync::OnceLock;
use std::time::Instant;

/// `INACTIVITY_TIMEOUT_FOR_SESSION_IN_MS`.
pub const INACTIVITY_TIMEOUT_FOR_SESSION_IN_MS: u64 = 3000;
/// `MIN_CHARACTERS_COMMITTED`.
pub const MIN_CHARACTERS_COMMITTED: u64 = 10;
/// `MIN_SESSION_DURATION_IN_MS`, which is one second.
pub const MIN_SESSION_DURATION_IN_MS: TimeDelta = TimeDelta::from_secs(1);

/// `base::DefaultClock`: the wall clock and a monotonic clock.
#[derive(Debug, Default)]
pub struct DefaultClock;

fn process_start() -> &'static Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now)
}

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        Time::UNIX_EPOCH + TimeDelta::from_micros(since_epoch.as_micros() as i64)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = process_start().elapsed();
        TimeTicks::default() + TimeDelta::from_micros(elapsed.as_micros() as i64)
    }
}

static DEFAULT_CLOCK: DefaultClock = DefaultClock;

/// `ash::TypingSessionManager`.
pub struct TypingSessionManager<'a> {
    characters_committed_this_session_count: u64,
    session_start_time: Time,
    last_user_action_time: Time,
    clock: &'a dyn Clock,
    is_active: bool,
    histograms: Histograms,
}

impl<'a> TypingSessionManager<'a> {
    /// `TypingSessionManager(base::Clock* clock)`. A `None` clock means
    /// `base::DefaultClock`.
    pub fn new(clock: Option<&'a dyn Clock>, histograms: Histograms) -> Self {
        let clock: &'a dyn Clock = match clock {
            Some(clock) => clock,
            None => &DEFAULT_CLOCK,
        };
        let now = clock.now();
        Self {
            characters_committed_this_session_count: 0,
            session_start_time: now,
            last_user_action_time: now,
            clock,
            is_active: false,
            histograms,
        }
    }

    /// Called whenever user activity is detected, to keep the session going.
    pub fn heartbeat(&mut self) {
        let current_time = self.clock.now();

        // If too much time has passed, end the previous session and start a
        // new one.
        if self.is_active
            && self.last_user_action_time
                + TimeDelta::from_millis(INACTIVITY_TIMEOUT_FOR_SESSION_IN_MS as i64)
                < current_time
        {
            self.end_and_record_session();
        }

        self.last_user_action_time = current_time;

        // If no session is active, create a new one here.
        if !self.is_active {
            self.is_active = true;
            self.session_start_time = current_time;
            self.characters_committed_this_session_count = 0;
        }
    }

    /// Records that `character_count` characters were committed. This also
    /// calls `heartbeat`.
    pub fn commit_characters(&mut self, character_count: u64) {
        self.heartbeat();
        // The C++ counter is unsigned and wraps around.
        self.characters_committed_this_session_count = self
            .characters_committed_this_session_count
            .wrapping_add(character_count);
    }

    /// Ends the typing session, records its metrics, and starts afresh.
    pub fn end_and_record_session(&mut self) {
        // Only record sessions where at least 10 characters were entered.
        let time_taken = self.last_user_action_time - self.session_start_time;
        if self.characters_committed_this_session_count >= MIN_CHARACTERS_COMMITTED
            && time_taken >= MIN_SESSION_DURATION_IN_MS
        {
            self.histograms
                .record("InputMethod.SessionDuration", time_taken.in_millis());
            self.histograms.record(
                "InputMethod.CharactersPerSession",
                i64::try_from(self.characters_committed_this_session_count).unwrap_or(i64::MAX),
            );
        }

        // Reset the typing session.
        self.characters_committed_this_session_count = 0;
        self.is_active = false;
        self.session_start_time = self.clock.now();
        self.last_user_action_time = self.clock.now();
    }
}

impl Drop for TypingSessionManager<'_> {
    /// `~TypingSessionManager()` ends the session.
    fn drop(&mut self) {
        self.end_and_record_session();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    fn histogram_samples(histograms: &Histograms) -> (Vec<i64>, Vec<i64>) {
        (
            histograms.samples("InputMethod.SessionDuration"),
            histograms.samples("InputMethod.CharactersPerSession"),
        )
    }

    #[test]
    fn record_metrics_for_simple_typing_session() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut manager = TypingSessionManager::new(Some(&clock), histograms.clone());

        assert_eq!((vec![], vec![]), histogram_samples(&histograms));
        manager.commit_characters(15);
        clock.advance(TimeDelta::from_secs(1));
        manager.commit_characters(20);
        clock.advance(TimeDelta::from_secs(2));
        manager.end_and_record_session();
        assert_eq!((vec![1000], vec![35]), histogram_samples(&histograms));

        manager.commit_characters(25);
        clock.advance(TimeDelta::from_millis(500));
        clock.advance(TimeDelta::from_secs(1));
        manager.commit_characters(30);
        clock.advance(TimeDelta::from_secs(2));
        manager.end_and_record_session();
        assert_eq!(2, histograms.total("InputMethod.SessionDuration"));
        assert_eq!(1, histograms.count("InputMethod.SessionDuration", 1500));
        assert_eq!(2, histograms.total("InputMethod.CharactersPerSession"));
        assert_eq!(1, histograms.count("InputMethod.CharactersPerSession", 55));
    }

    #[test]
    fn record_metrics_for_automatically_ended_typing_session() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut manager = TypingSessionManager::new(Some(&clock), histograms.clone());

        manager.commit_characters(15);
        clock.advance(TimeDelta::from_secs(1));
        manager.commit_characters(20);
        clock.advance(TimeDelta::from_secs(4));
        manager.commit_characters(25);
        assert_eq!((vec![1000], vec![35]), histogram_samples(&histograms));

        clock.advance(TimeDelta::from_millis(500));
        clock.advance(TimeDelta::from_secs(1));
        manager.commit_characters(30);
        clock.advance(TimeDelta::from_secs(4));
        manager.heartbeat();
        assert_eq!(2, histograms.total("InputMethod.SessionDuration"));
        assert_eq!(1, histograms.count("InputMethod.SessionDuration", 1500));
        assert_eq!(2, histograms.total("InputMethod.CharactersPerSession"));
        assert_eq!(1, histograms.count("InputMethod.CharactersPerSession", 55));
    }

    #[test]
    fn do_not_record_invalid_typing_session_manually_ended() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut manager = TypingSessionManager::new(Some(&clock), histograms.clone());

        manager.commit_characters(1);
        clock.advance(TimeDelta::from_secs(1));
        manager.commit_characters(2);
        clock.advance(TimeDelta::from_secs(2));
        manager.end_and_record_session();
        assert_eq!((vec![], vec![]), histogram_samples(&histograms));

        manager.commit_characters(3);
        clock.advance(TimeDelta::from_millis(500));
        clock.advance(TimeDelta::from_secs(1));
        manager.commit_characters(4);
        clock.advance(TimeDelta::from_secs(2));
        manager.end_and_record_session();
        assert_eq!((vec![], vec![]), histogram_samples(&histograms));
    }

    #[test]
    fn do_not_record_invalid_typing_session_automatically_ended() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut manager = TypingSessionManager::new(Some(&clock), histograms.clone());

        manager.commit_characters(1);
        clock.advance(TimeDelta::from_secs(1));
        manager.commit_characters(2);
        clock.advance(TimeDelta::from_secs(4));
        manager.commit_characters(3);
        assert_eq!((vec![], vec![]), histogram_samples(&histograms));

        clock.advance(TimeDelta::from_millis(500));
        clock.advance(TimeDelta::from_secs(1));
        manager.commit_characters(4);
        clock.advance(TimeDelta::from_secs(4));
        manager.heartbeat();
        assert_eq!((vec![], vec![]), histogram_samples(&histograms));
    }

    #[test]
    fn do_not_record_too_short_typing_session() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut manager = TypingSessionManager::new(Some(&clock), histograms.clone());

        manager.commit_characters(15);
        clock.advance(TimeDelta::from_millis(500));
        manager.commit_characters(20);
        clock.advance(TimeDelta::from_secs(2));
        manager.end_and_record_session();
        assert_eq!((vec![], vec![]), histogram_samples(&histograms));

        manager.commit_characters(25);
        clock.advance(TimeDelta::from_millis(500));
        clock.advance(TimeDelta::from_secs(1));
        manager.commit_characters(30);
        clock.advance(TimeDelta::from_secs(2));
        manager.end_and_record_session();
        assert_eq!(1, histograms.total("InputMethod.SessionDuration"));
        assert_eq!(1, histograms.count("InputMethod.SessionDuration", 1500));
        assert_eq!(1, histograms.total("InputMethod.CharactersPerSession"));
        assert_eq!(1, histograms.count("InputMethod.CharactersPerSession", 55));
    }
}
