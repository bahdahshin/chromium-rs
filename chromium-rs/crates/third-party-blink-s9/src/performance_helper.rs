// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `third_party/blink/renderer/platform/scheduler/main_thread/performance_helper.h` and `.cc`.
//!
//! The state machine is the C++ one. The platform callback is a boxed closure,
//! which returns whether the platform accepted the state.

use chromium_base::time::{TimeDelta, TimeTicks};

use crate::lazy_now::LazyNow;

/// `PerformanceHelper::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Cap maximum performance / energy (e.g., disallow big cores while idle).
    Efficient,
    /// Default unrestricted scheduling across all cores.
    Normal,
    /// Lift minimum performance floor (e.g., exclude little cores during
    /// foreground page loads).
    HighPerformance,
}

/// `PerformanceHelper::UpdateStateCallback`: applies a state and returns true
/// if the platform accepted the change.
pub type UpdateStateCallback = Box<dyn Fn(State) -> bool>;

/// `PerformanceHelper::Params`. The default has no callback, which
/// [`PerformanceHelper::configure`] requires.
#[derive(Default)]
pub struct Params {
    /// When true, transitions to `State::Efficient` whenever no boost is active.
    pub enable_efficiency_mode: bool,
    pub loading_boost: TimeDelta,
    pub scrolling_boost: TimeDelta,
    pub input_boost: TimeDelta,
    /// Positive duration enables `State::HighPerformance` for
    /// `BoostType::HighPerformancePageLoad` while
    /// `set_high_performance_allowed(true)` holds.
    pub high_performance_loading_boost: TimeDelta,
    /// If positive, periodically re-invokes `callback` while in
    /// `State::HighPerformance`.
    pub high_performance_reapply_interval: TimeDelta,
    pub callback: Option<UpdateStateCallback>,
}

/// `PerformanceHelper::BoostType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoostType {
    /// A main-thread blocking scroll.
    Scroll,
    /// Discrete input needing short responsiveness.
    TapOrTyping,
    /// Page load or navigation.
    PageLoad,
    /// Visible outermost cross-document load.
    HighPerformancePageLoad,
}

/// `blink::scheduler::PerformanceHelper`.
pub struct PerformanceHelper {
    params: Params,
    /// Active deadline for `State::Normal` (before returning to
    /// `State::Efficient`); null means unarmed or expired.
    normal_expires_at: TimeTicks,
    /// Active deadline for `State::HighPerformance`; null means unarmed or expired.
    high_perf_expires_at: TimeTicks,
    /// Time when `params.callback` last returned true. Used to rate-limit
    /// periodic high-performance re-applications.
    last_applied_time: TimeTicks,
    high_performance_allowed: bool,
    /// Last state accepted by the callback (used for debouncing and teardown).
    state: State,
}

/// `duration.is_positive()`.
fn is_positive(duration: TimeDelta) -> bool {
    duration.in_micros() > 0
}

impl PerformanceHelper {
    /// The default constructor of the C++ class. The helper does nothing until
    /// it is configured.
    pub fn new() -> Self {
        Self {
            params: Params::default(),
            normal_expires_at: TimeTicks::default(),
            high_perf_expires_at: TimeTicks::default(),
            last_applied_time: TimeTicks::default(),
            high_performance_allowed: false,
            state: State::Normal,
        }
    }

    /// `Configure`: sets the parameters. It must be called once, before any
    /// other method, with a callback.
    ///
    /// # Panics
    ///
    /// Panics if `params` has no callback, or if the helper is already
    /// configured (the C++ `CHECK`s).
    pub fn configure(&mut self, params: Params) {
        assert!(params.callback.is_some(), "Configure needs a callback");
        assert!(self.params.callback.is_none(), "Configure called twice");
        self.params = params;
    }

    /// `SetHighPerformanceAllowed`: controls whether `State::HighPerformance`
    /// may currently be applied, and invokes the callback if the state must
    /// change.
    pub fn set_high_performance_allowed(&mut self, allowed: bool, now: &mut LazyNow<'_>) {
        if self.high_performance_allowed == allowed {
            return;
        }
        self.high_performance_allowed = allowed;
        // Skip re-evaluation (and clock reads) unless a high-performance window is
        // armed or active; otherwise toggling eligibility cannot change state.
        if self.high_perf_expires_at.is_null() && self.state != State::HighPerformance {
            return;
        }
        self.maybe_update_state_and_invoke_callback(now);
    }

    /// `NeedsCheck`.
    fn needs_check(&self) -> bool {
        if self.params.callback.is_none() {
            return false;
        }
        // Keep checking while a high-performance window is armed or active so
        // expiry and periodic re-applies run on time.
        if !self.high_perf_expires_at.is_null() || self.state == State::HighPerformance {
            return true;
        }
        // Once efficiency mode has settled into `Efficient` with no newer boost,
        // task completions cannot change state until `add` arms a new deadline.
        self.params.enable_efficiency_mode
            && (self.state != State::Efficient || !self.normal_expires_at.is_null())
    }

    /// `GetDuration`: how long a boost of `boost_type` lasts.
    fn get_duration(&self, boost_type: BoostType) -> TimeDelta {
        match boost_type {
            BoostType::Scroll => self.params.scrolling_boost,
            BoostType::TapOrTyping => self.params.input_boost,
            BoostType::PageLoad => self.params.loading_boost,
            BoostType::HighPerformancePageLoad => self.params.high_performance_loading_boost,
        }
    }

    /// `Add`: extends the boost deadline for `boost_type` and invokes the
    /// callback if the desired state changed or must be applied again.
    pub fn add(&mut self, boost_type: BoostType, now: &mut LazyNow<'_>) {
        if self.params.callback.is_none() {
            return;
        }
        if boost_type == BoostType::HighPerformancePageLoad {
            if is_positive(self.params.high_performance_loading_boost) {
                self.high_perf_expires_at = std::cmp::max(
                    self.high_perf_expires_at,
                    now.now() + self.params.high_performance_loading_boost,
                );
                // Only re-evaluate immediately when high-performance mode is allowed;
                // otherwise leave the deadline armed without triggering an unrelated
                // efficiency transition before the caller's page-load boost runs.
                if self.high_performance_allowed {
                    self.maybe_update_state_and_invoke_callback(now);
                }
            }
            return;
        }
        if self.params.enable_efficiency_mode {
            self.normal_expires_at = std::cmp::max(
                self.normal_expires_at,
                now.now() + self.get_duration(boost_type),
            );
        }
        self.maybe_update_state_and_invoke_callback(now);
    }

    /// `MaybeUpdateStateAndInvokeCallback`: recomputes the state from the
    /// active deadlines and invokes the callback as needed. It must be called
    /// periodically, even when no input has changed, so that time-based
    /// transitions run.
    pub fn maybe_update_state_and_invoke_callback(&mut self, now: &mut LazyNow<'_>) {
        if !self.needs_check() {
            return;
        }

        let cur = now.now();
        if cur >= self.high_perf_expires_at {
            self.high_perf_expires_at = TimeTicks::default();
        }
        if cur >= self.normal_expires_at {
            self.normal_expires_at = TimeTicks::default();
        }

        // An active foreground page load (`HighPerformance`) overrides idle
        // efficiency capping (`Efficient`).
        let mut target = State::Normal;
        if !self.high_perf_expires_at.is_null() && self.high_performance_allowed {
            target = State::HighPerformance;
        } else if self.params.enable_efficiency_mode && self.normal_expires_at.is_null() {
            target = State::Efficient;
        }

        let state_changed = target != self.state;
        // Periodically re-apply `State::HighPerformance` when configured.
        let should_reapply = !state_changed
            && target == State::HighPerformance
            && is_positive(self.params.high_performance_reapply_interval)
            && cur - self.last_applied_time >= self.params.high_performance_reapply_interval;

        if state_changed || should_reapply {
            let accepted = self
                .params
                .callback
                .as_ref()
                .is_some_and(|callback| callback(target));
            if accepted {
                self.state = target;
                self.last_applied_time = cur;
            } else if target == State::HighPerformance {
                // Give up for the rest of this load window on failure rather than
                // retrying on every subsequent tick.
                self.high_perf_expires_at = TimeTicks::default();
            }
        }
    }

    /// `current_state`: the last state the callback accepted.
    pub fn current_state(&self) -> State {
        self.state
    }
}

impl Default for PerformanceHelper {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PerformanceHelper {
    /// `~PerformanceHelper`: restores `State::Normal` when leaving a
    /// non-normal state, so that a thread reused by a later scheduler does not
    /// keep restricted affinity.
    fn drop(&mut self) {
        if self.params.callback.is_some() && self.state != State::Normal {
            let accepted = self
                .params
                .callback
                .as_ref()
                .is_some_and(|callback| callback(State::Normal));
            if accepted {
                self.state = State::Normal;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

    use super::*;

    /// `T(ms)`: a time `ms` milliseconds after the origin.
    fn t(ms: i64) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_millis(ms))
    }

    /// The calls that a mock callback expects, in order, and what each returns.
    /// The expectations are checked when the callback is called, and with
    /// [`Expectations::verify`] when the test ends.
    #[derive(Clone, Default)]
    struct Expectations {
        queue: Rc<RefCell<VecDeque<(State, bool)>>>,
    }

    impl Expectations {
        fn new(calls: &[(State, bool)]) -> Self {
            Self {
                queue: Rc::new(RefCell::new(calls.iter().copied().collect())),
            }
        }

        /// The callback to give to the helper. An unexpected call fails.
        fn callback(&self) -> UpdateStateCallback {
            let queue = Rc::clone(&self.queue);
            Box::new(move |state| {
                let next = queue.borrow_mut().pop_front();
                match next {
                    Some((expected, result)) => {
                        assert_eq!(state, expected, "unexpected state");
                        result
                    }
                    None => panic!("unexpected call with {state:?}"),
                }
            })
        }

        /// Fails if some expected call did not happen.
        fn verify(&self) {
            assert!(
                self.queue.borrow().is_empty(),
                "expected calls that did not happen: {:?}",
                self.queue.borrow()
            );
        }
    }

    /// A clock that moves only when the test sets it.
    struct TestTickClock(Cell<TimeTicks>);

    impl Clock for TestTickClock {
        fn now(&self) -> Time {
            Time::UNIX_EPOCH + self.0.get().since_origin()
        }
        fn now_ticks(&self) -> TimeTicks {
            self.0.get()
        }
    }

    fn add_at(helper: &mut PerformanceHelper, boost_type: BoostType, ms: i64) {
        let mut now = LazyNow::from_ticks(t(ms));
        helper.add(boost_type, &mut now);
    }

    fn update_at(helper: &mut PerformanceHelper, ms: i64) {
        let mut now = LazyNow::from_ticks(t(ms));
        helper.maybe_update_state_and_invoke_callback(&mut now);
    }

    fn set_high_performance_allowed_at(helper: &mut PerformanceHelper, allowed: bool, ms: i64) {
        let mut now = LazyNow::from_ticks(t(ms));
        helper.set_high_performance_allowed(allowed, &mut now);
    }

    /// The parameters of the fixture: efficiency mode with the three boosts.
    fn fixture_params(callback: UpdateStateCallback) -> Params {
        Params {
            enable_efficiency_mode: true,
            input_boost: TimeDelta::from_millis(100),
            loading_boost: TimeDelta::from_millis(1000),
            scrolling_boost: TimeDelta::from_millis(500),
            callback: Some(callback),
            ..Default::default()
        }
    }

    #[test]
    fn add_and_expires() {
        let expectations = Expectations::new(&[
            // First time we call, without adding anything, we should be efficient.
            (State::Efficient, true),
            // Multiple updates during the boosted period should be de-bounced.
            (State::Normal, true),
            // After the tap boost expires at T(1100), should return to efficient.
            (State::Efficient, true),
            // Upon destruction of the helper, should restore normal.
            (State::Normal, true),
        ]);
        let mut helper = PerformanceHelper::new();
        helper.configure(fixture_params(expectations.callback()));

        // First time we call, without adding anything, we should be efficient.
        update_at(&mut helper, 0);

        // Add a long boost; callback should be called immediately with Normal.
        add_at(&mut helper, BoostType::PageLoad, 1);
        update_at(&mut helper, 2); // Should be de-bounced.
        update_at(&mut helper, 3); // Should be de-bounced.

        // Add a secondary boost, deadline should not be extended.
        add_at(&mut helper, BoostType::Scroll, 100);
        update_at(&mut helper, 700); // Should be de-bounced.

        // Add another boost, deadline should be extended to T(1100).
        add_at(&mut helper, BoostType::TapOrTyping, 1000);
        update_at(&mut helper, 1050); // Should be de-bounced.

        // Check the expiry of that boost.
        update_at(&mut helper, 1500); // Back to efficiency.

        drop(helper);
        expectations.verify();
    }

    #[test]
    fn steps_through_three_states_and_respects_allowed_guard() {
        let expectations = Expectations::new(&[
            (State::Efficient, true),
            // High-performance boost overrides efficiency directly without an
            // intermediate Normal transition.
            (State::HighPerformance, true),
            // Disallowing high performance drops to Normal while the standard load
            // boost is active, then re-allowing restores HighPerformance.
            (State::Normal, true),
            (State::HighPerformance, true),
            // Expiry of the high-performance window steps down to Normal, then the
            // efficiency expiry steps down to Efficient.
            (State::Normal, true),
            (State::Efficient, true),
            // The final high-performance boost is restored to Normal on destruction.
            (State::HighPerformance, true),
            (State::Normal, true),
        ]);

        let mut helper = PerformanceHelper::new();
        helper.configure(Params {
            enable_efficiency_mode: true,
            loading_boost: TimeDelta::from_millis(3000),
            high_performance_loading_boost: TimeDelta::from_millis(1000),
            callback: Some(expectations.callback()),
            ..Default::default()
        });

        // Allowing high performance while no window is armed must not sample the
        // clock or trigger an unrelated efficiency transition.
        let clock = TestTickClock(Cell::new(t(0)));
        let mut initial_now = LazyNow::from_clock(&clock);
        helper.set_high_performance_allowed(true, &mut initial_now);
        assert!(!initial_now.has_value());

        update_at(&mut helper, 0);
        assert_eq!(helper.current_state(), State::Efficient);

        add_at(&mut helper, BoostType::HighPerformancePageLoad, 100);
        add_at(&mut helper, BoostType::PageLoad, 100);
        assert_eq!(helper.current_state(), State::HighPerformance);

        set_high_performance_allowed_at(&mut helper, false, 200);
        assert_eq!(helper.current_state(), State::Normal);

        set_high_performance_allowed_at(&mut helper, true, 300);
        assert_eq!(helper.current_state(), State::HighPerformance);

        update_at(&mut helper, 1200);
        assert_eq!(helper.current_state(), State::Normal);

        update_at(&mut helper, 3200);
        assert_eq!(helper.current_state(), State::Efficient);

        // Leave in HighPerformance so the drop verifies the restore to Normal.
        add_at(&mut helper, BoostType::HighPerformancePageLoad, 4000);
        assert_eq!(helper.current_state(), State::HighPerformance);

        drop(helper);
        expectations.verify();
    }

    #[test]
    fn drops_window_on_failure_and_periodic_reapply() {
        let expectations = Expectations::new(&[
            // Initial transient failure drops the current load window without
            // retrying on subsequent updates.
            (State::HighPerformance, false),
            // A new load window arms cleanly and succeeds.
            (State::HighPerformance, true),
            // Periodic re-apply fires once 50ms elapses and succeeds; a subsequent
            // failure drops the rest of the window, and the next update restores
            // Normal rather than retrying.
            (State::HighPerformance, true),
            (State::HighPerformance, false),
            (State::Normal, true),
        ]);

        let mut helper = PerformanceHelper::new();
        helper.configure(Params {
            high_performance_loading_boost: TimeDelta::from_millis(1000),
            high_performance_reapply_interval: TimeDelta::from_millis(50),
            callback: Some(expectations.callback()),
            ..Default::default()
        });
        set_high_performance_allowed_at(&mut helper, true, 0);

        // Efficiency boosts are ignored without sampling the clock when
        // `enable_efficiency_mode` is false and no high-performance window is armed.
        let clock = TestTickClock(Cell::new(t(50)));
        let mut settled_now = LazyNow::from_clock(&clock);
        helper.add(BoostType::PageLoad, &mut settled_now);
        assert!(!settled_now.has_value());
        assert_eq!(helper.current_state(), State::Normal);

        // Initial failure drops the current window so that later updates do not
        // sample the clock or retry.
        add_at(&mut helper, BoostType::HighPerformancePageLoad, 100);
        assert_eq!(helper.current_state(), State::Normal);
        clock.0.set(t(110));
        let mut after_initial_failure = LazyNow::from_clock(&clock);
        helper.maybe_update_state_and_invoke_callback(&mut after_initial_failure);
        assert!(!after_initial_failure.has_value());
        assert_eq!(helper.current_state(), State::Normal);

        // The next navigation arms a fresh window and succeeds.
        add_at(&mut helper, BoostType::HighPerformancePageLoad, 200);
        assert_eq!(helper.current_state(), State::HighPerformance);

        // Before 50ms elapse, no re-apply runs.
        update_at(&mut helper, 230);
        // At +50ms (T(250)), the periodic re-apply succeeds.
        update_at(&mut helper, 250);
        assert_eq!(helper.current_state(), State::HighPerformance);
        // At +50ms (T(300)), the periodic re-apply fails. That drops the rest of
        // the window, and the state stays HighPerformance until the next update.
        update_at(&mut helper, 300);
        assert_eq!(helper.current_state(), State::HighPerformance);
        update_at(&mut helper, 310);
        assert_eq!(helper.current_state(), State::Normal);
        // Once restored to Normal, later updates do not sample the clock.
        clock.0.set(t(400));
        let mut after_reapply_failure = LazyNow::from_clock(&clock);
        helper.maybe_update_state_and_invoke_callback(&mut after_reapply_failure);
        assert!(!after_reapply_failure.has_value());
        assert_eq!(helper.current_state(), State::Normal);

        drop(helper);
        expectations.verify();

        // With a zero `high_performance_reapply_interval`, no periodic re-apply fires.
        let no_reapply_expectations =
            Expectations::new(&[(State::HighPerformance, true), (State::Normal, true)]);
        let mut no_reapply = PerformanceHelper::new();
        no_reapply.configure(Params {
            high_performance_loading_boost: TimeDelta::from_millis(1000),
            callback: Some(no_reapply_expectations.callback()),
            ..Default::default()
        });
        set_high_performance_allowed_at(&mut no_reapply, true, 500);
        add_at(&mut no_reapply, BoostType::HighPerformancePageLoad, 500);
        update_at(&mut no_reapply, 700);
        update_at(&mut no_reapply, 1500);
        assert_eq!(no_reapply.current_state(), State::Normal);

        drop(no_reapply);
        no_reapply_expectations.verify();
    }
}
