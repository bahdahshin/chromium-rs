// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/trees/low_latency_decider.h` and `.cc`.
//!
//! The C++ `base::DefaultTickClock` singleton is a clock value here, one for
//! each decider. Both read the same monotonic time.

use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

/// `cc::LowLatencyDeadlineState`: the deadline until which frames prefer
/// low-latency selection. It is shared between threads.
///
/// The deadline is kept in microseconds since the origin. 0 means none.
#[derive(Debug, Default)]
pub struct LowLatencyDeadlineState {
    until_us: AtomicI64,
}

/// `ToDeadlineMicroseconds`: the ticks in microseconds, and 0 for a negative value.
fn to_deadline_microseconds(ticks: TimeTicks) -> i64 {
    ticks.since_origin().in_micros().max(0)
}

impl LowLatencyDeadlineState {
    /// `LowLatencyDeadlineState()`: no deadline.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SetUntil(until, tighten_only)`. Sets the deadline. A null `until` clears it.
    /// With `tighten_only` the deadline only moves earlier, and is never armed or
    /// extended.
    pub fn set_until(&self, until: TimeTicks, tighten_only: bool) {
        let target_us = to_deadline_microseconds(until);
        if !tighten_only {
            self.until_us.store(target_us, Ordering::Relaxed);
            return;
        }
        let mut current = self.until_us.load(Ordering::Relaxed);
        while current > 0 && (target_us == 0 || target_us < current) {
            match self.until_us.compare_exchange_weak(
                current,
                target_us,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
    }

    /// `Clear()`.
    pub fn clear(&self) {
        self.until_us.store(0, Ordering::Relaxed);
    }

    /// `LoadUntil()`: the deadline, or a null time when cleared.
    pub fn load_until(&self) -> TimeTicks {
        let until_us = self.until_us.load(Ordering::Relaxed);
        if until_us > 0 {
            TimeTicks::from_origin(TimeDelta::from_micros(until_us))
        } else {
            TimeTicks::default()
        }
    }

    /// `ClearIfEquals(expected)`: clears the deadline only if it still is
    /// `expected`. A concurrent new deadline is kept.
    pub fn clear_if_equals(&self, expected: TimeTicks) {
        let expected_us = to_deadline_microseconds(expected);
        if expected_us <= 0 {
            return;
        }
        let _ =
            self.until_us
                .compare_exchange(expected_us, 0, Ordering::Relaxed, Ordering::Relaxed);
    }
}

/// The clock of the decider: the monotonic time since the first use in this
/// process, and the wall clock.
struct DefaultTickClock;

fn process_start() -> &'static Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now)
}

impl Clock for DefaultTickClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = process_start().elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        // Start at one second, so that no tick is null.
        TimeTicks::from_origin(TimeDelta::from_secs(1) + TimeDelta::from_micros(micros))
    }
}

/// `cc::LowLatencyDecider`: decides whether the frames of the compositor prefer
/// low latency, from the deadline of input events and the scroll state.
pub struct LowLatencyDecider {
    trees_in_viz_in_viz_process: bool,
    deadline_state: Option<Arc<LowLatencyDeadlineState>>,
    tick_clock: Rc<dyn Clock>,
    /// Only used when `trees_in_viz_in_viz_process` is true.
    low_latency_until_from_client: TimeTicks,
}

impl LowLatencyDecider {
    /// `LowLatencyDecider(trees_in_viz_in_viz_process)`.
    pub fn new(trees_in_viz_in_viz_process: bool) -> Self {
        Self {
            trees_in_viz_in_viz_process,
            deadline_state: None,
            tick_clock: Rc::new(DefaultTickClock),
            low_latency_until_from_client: TimeTicks::default(),
        }
    }

    /// `SetDeadlineState(state)`: the deadline is shared with the other side.
    pub fn set_deadline_state(&mut self, state: Arc<LowLatencyDeadlineState>) {
        self.deadline_state = Some(state);
    }

    /// `SetUntilForTesting(until, tighten_only)`. Creates the deadline state if
    /// there is none.
    pub fn set_until_for_testing(&mut self, until: TimeTicks, tighten_only: bool) {
        let state = self
            .deadline_state
            .get_or_insert_with(|| Arc::new(LowLatencyDeadlineState::new()));
        state.set_until(until, tighten_only);
    }

    /// `OnInputEvent()`: an input event clears the deadline.
    pub fn on_input_event(&mut self) {
        if let Some(state) = &self.deadline_state {
            state.clear();
        }
        self.low_latency_until_from_client = TimeTicks::default();
    }

    /// `SetLowLatencyUntilFromClient(until)`.
    pub fn set_low_latency_until_from_client(&mut self, low_latency_until: TimeTicks) {
        self.low_latency_until_from_client = low_latency_until;
    }

    /// `SetTickClockForTesting(tick_clock)`. `None` gives the default clock.
    pub fn set_tick_clock_for_testing(&mut self, tick_clock: Option<Rc<dyn Clock>>) {
        self.tick_clock = tick_clock.unwrap_or_else(|| Rc::new(DefaultTickClock));
    }

    /// `UpdateAndQueryLowLatencyUntil(is_actively_scrolling)`: the active deadline,
    /// or `None`. The deadline is cleared when it is unset, expired, or a scroll is
    /// under way.
    pub fn update_and_query_low_latency_until(
        &mut self,
        is_actively_scrolling: bool,
    ) -> Option<TimeTicks> {
        if self.trees_in_viz_in_viz_process {
            if self.low_latency_until_from_client.is_null() {
                return None;
            }
            if is_actively_scrolling
                || self.tick_clock.now_ticks() >= self.low_latency_until_from_client
            {
                self.low_latency_until_from_client = TimeTicks::default();
                return None;
            }
            return Some(self.low_latency_until_from_client);
        }

        let state = self.deadline_state.as_ref()?;
        let until = state.load_until();
        if until.is_null() {
            return None;
        }
        if is_actively_scrolling || self.tick_clock.now_ticks() >= until {
            state.clear_if_equals(until);
            return None;
        }
        Some(until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    fn ticks(micros: i64) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }

    #[test]
    fn deadline_state_set_clear_and_tighten() {
        let state = LowLatencyDeadlineState::new();
        assert!(state.load_until().is_null());
        state.set_until(ticks(1000), false);
        assert_eq!(state.load_until(), ticks(1000));
        // Tightening only moves the deadline earlier.
        state.set_until(ticks(2000), true);
        assert_eq!(state.load_until(), ticks(1000));
        state.set_until(ticks(500), true);
        assert_eq!(state.load_until(), ticks(500));
        // A null deadline is the earliest one, so tightening to it clears the deadline.
        state.set_until(TimeTicks::default(), true);
        assert!(state.load_until().is_null());
        // Clearing with a different value keeps it.
        state.set_until(ticks(500), false);
        state.clear_if_equals(ticks(400));
        assert_eq!(state.load_until(), ticks(500));
        state.clear_if_equals(ticks(500));
        assert!(state.load_until().is_null());
        state.set_until(ticks(10), false);
        state.clear();
        assert!(state.load_until().is_null());
    }

    #[test]
    fn query_expires_with_the_clock() {
        let clock = TestClock::default();
        let mut decider = LowLatencyDecider::new(false);
        decider.set_tick_clock_for_testing(Some(Rc::new(clock.clone())));
        assert_eq!(decider.update_and_query_low_latency_until(false), None);

        let now = TimeTicks::default() + TimeDelta::from_days(1);
        decider.set_until_for_testing(now + TimeDelta::from_millis(10), false);
        assert_eq!(
            decider.update_and_query_low_latency_until(false),
            Some(now + TimeDelta::from_millis(10))
        );
        // An active scroll clears the deadline.
        assert_eq!(decider.update_and_query_low_latency_until(true), None);
        assert_eq!(decider.update_and_query_low_latency_until(false), None);

        decider.set_until_for_testing(now + TimeDelta::from_millis(10), false);
        clock.advance(TimeDelta::from_millis(10));
        assert_eq!(decider.update_and_query_low_latency_until(false), None);
    }

    #[test]
    fn input_event_clears_the_shared_deadline() {
        let state = Arc::new(LowLatencyDeadlineState::new());
        let mut decider = LowLatencyDecider::new(false);
        decider.set_deadline_state(Arc::clone(&state));
        state.set_until(ticks(5_000_000_000), false);
        assert!(decider.update_and_query_low_latency_until(false).is_some());
        decider.on_input_event();
        assert!(state.load_until().is_null());
        assert_eq!(decider.update_and_query_low_latency_until(false), None);
    }

    #[test]
    fn viz_process_uses_the_client_deadline() {
        let clock = TestClock::default();
        let mut decider = LowLatencyDecider::new(true);
        decider.set_tick_clock_for_testing(Some(Rc::new(clock.clone())));
        let now = TimeTicks::default() + TimeDelta::from_days(1);
        decider.set_low_latency_until_from_client(now + TimeDelta::from_millis(5));
        assert_eq!(
            decider.update_and_query_low_latency_until(false),
            Some(now + TimeDelta::from_millis(5))
        );
        decider.on_input_event();
        assert_eq!(decider.update_and_query_low_latency_until(false), None);
    }
}
