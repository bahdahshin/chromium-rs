// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/compositor/compositor_animation_observer.h` and `.cc`.
//!
//! The C++ class has two pure virtual methods, `OnAnimationStep` and
//! `OnCompositingShuttingDown`. They are the trait `CompositorAnimationObserver`
//! here. The struct `CompositorAnimationObserverTimer` keeps the state that
//! the C++ base class keeps. The C++ `Now()` calls are replaced by a `now`
//! argument, so the caller chooses the clock.
//!
//! The C++ `TRACE_EVENT` and the `base::debug::BeingDebugged()` check of
//! `NotifyFailure` are not ported. The failure is written to standard error.

use std::cell::Cell;

use chromium_base::time::{TimeDelta, TimeTicks};

thread_local! {
    /// Setting to false disables the check globally, for this thread.
    static DEFAULT_CHECK_ACTIVE_DURATION: Cell<bool> = const { Cell::new(true) };
}

/// The time after which an animation is reported as too long.
const THRESHOLD: TimeDelta = TimeDelta::from_secs(60);

/// The methods that a subclass of `CompositorAnimationObserver` implements.
/// `Compositor` is the type of the compositor that shuts down.
pub trait CompositorAnimationObserver<Compositor: ?Sized> {
    /// Called on each animation step, with the timestamp of the step.
    fn on_animation_step(&mut self, timestamp: TimeTicks);
    /// Called when the compositor shuts down.
    fn on_compositing_shutting_down(&mut self, compositor: &Compositor);
}

/// The state of `CompositorAnimationObserver`: whether the animation has been
/// started, and since when.
#[derive(Clone, Debug)]
pub struct CompositorAnimationObserverTimer {
    check_active_duration: bool,
    location: String,
    start: Option<TimeTicks>,
}

impl CompositorAnimationObserverTimer {
    /// `location` names the place that created the observer, for the log.
    pub fn new(location: impl Into<String>) -> Self {
        Self {
            check_active_duration: true,
            location: location.into(),
            start: None,
        }
    }

    /// Starts the timer at `now`, if the check is enabled.
    pub fn start(&mut self, now: TimeTicks) {
        if DEFAULT_CHECK_ACTIVE_DURATION.with(Cell::get) && self.check_active_duration {
            self.start = Some(now);
        }
    }

    /// Checks whether the animation has been active for too long at `now`.
    /// If so, the failure is reported, the timer stops, and the elapsed time
    /// is returned.
    pub fn check(&mut self, now: TimeTicks) -> Option<TimeDelta> {
        let elapsed = self.elapsed_over_threshold(now)?;
        self.notify_failure(elapsed);
        self.start = None;
        Some(elapsed)
    }

    /// Like [`check`](Self::check), but the failure is reported by `notify`
    /// instead of the default report. This takes the place of an override of
    /// the C++ virtual `NotifyFailure`.
    pub fn check_with(
        &mut self,
        now: TimeTicks,
        notify: impl FnOnce(TimeDelta),
    ) -> Option<TimeDelta> {
        let elapsed = self.elapsed_over_threshold(now)?;
        notify(elapsed);
        self.start = None;
        Some(elapsed)
    }

    /// The time that the animation has been active, if it has been active for
    /// longer than the threshold at `now`.
    fn elapsed_over_threshold(&self, now: TimeTicks) -> Option<TimeDelta> {
        let start = self.start?;
        let elapsed = now - start;
        (elapsed > THRESHOLD).then_some(elapsed)
    }

    /// Restarts the timer at `now`, if it is running.
    pub fn reset_if_active(&mut self, now: TimeTicks) {
        if self.start.is_some() {
            self.start = Some(now);
        }
    }

    /// Whether the timer is running. `is_active_for_test` in C++.
    pub fn is_active_for_test(&self) -> bool {
        self.start.is_some()
    }

    /// Sets whether the timer runs. This must be set before the observer is
    /// added to the compositor.
    pub fn set_check_active_duration(&mut self, check_active_duration: bool) {
        self.check_active_duration = check_active_duration;
    }

    /// Disables the check for all observers on this thread.
    pub fn disable_check_active_duration() {
        DEFAULT_CHECK_ACTIVE_DURATION.with(|enabled| enabled.set(false));
    }

    /// `NotifyFailure`: writes the message of `LOG(ERROR)` to standard error.
    fn notify_failure(&self, elapsed: TimeDelta) {
        eprintln!(
            "CompositorAnimationObserver is active for too long ({:.6}s) location={}",
            elapsed.in_secs_f64(),
            self.location
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_reports_only_after_the_threshold() {
        let mut timer = CompositorAnimationObserverTimer::new("test");
        let start = TimeTicks::default();
        timer.start(start);
        assert!(timer.is_active_for_test());
        assert_eq!(timer.check(start + TimeDelta::from_secs(30)), None);
        let elapsed = timer.check(start + TimeDelta::from_secs(61));
        assert_eq!(elapsed, Some(TimeDelta::from_secs(61)));
        assert!(!timer.is_active_for_test());
    }

    #[test]
    fn reset_if_active_moves_the_start() {
        let mut timer = CompositorAnimationObserverTimer::new("test");
        let start = TimeTicks::default();
        timer.reset_if_active(start);
        assert!(!timer.is_active_for_test());
        timer.start(start);
        timer.reset_if_active(start + TimeDelta::from_secs(50));
        assert_eq!(timer.check(start + TimeDelta::from_secs(61)), None);
        assert!(timer.check(start + TimeDelta::from_secs(111)).is_some());
    }

    #[test]
    fn check_with_reports_the_failure_to_the_hook() {
        let mut timer = CompositorAnimationObserverTimer::new("test");
        let start = TimeTicks::default();
        timer.start(start);
        let mut reported = None;
        let result = timer.check_with(start + TimeDelta::from_secs(30), |e| reported = Some(e));
        assert_eq!(result, None);
        assert_eq!(reported, None);
        let result = timer.check_with(start + TimeDelta::from_secs(61), |e| reported = Some(e));
        assert_eq!(result, Some(TimeDelta::from_secs(61)));
        assert_eq!(reported, Some(TimeDelta::from_secs(61)));
        assert!(!timer.is_active_for_test());
    }

    #[test]
    fn disabled_check_does_not_start() {
        let mut timer = CompositorAnimationObserverTimer::new("test");
        timer.set_check_active_duration(false);
        timer.start(TimeTicks::default());
        assert!(!timer.is_active_for_test());
    }
}
