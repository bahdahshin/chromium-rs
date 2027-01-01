// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Records the outcome and the latency of a Glic user interface invocation.
//!
//! Port of `chrome/browser/glic/public/glic_cui_tracker.{h,cc}`.
//!
//! The C++ class has virtual methods that its subclasses override:
//! `GetEventOutcome` and `GetHistogramMax`. Here they are the methods of
//! [`GlicCuiTrackerHooks`], which the tracker holds. The default hooks are the
//! base class behaviour. `GlicInstanceEvent` is the type parameter `E`: its
//! enum is in `chrome/browser/glic/service/metrics/metrics_types.h`, which is
//! not part of this slice.
//!
//! The histograms go to the [`Histograms`] handle that the caller passes in.
//! The time comes from a [`Clock`], `TimeTicks::Now()` in the C++.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `GlicCuiOutcome`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum GlicCuiOutcome {
    /// `kSuccess`.
    Success = 0,
    /// `kUnknownCancel`.
    UnknownCancel = 1,
    /// `kAbandoned`: the user explicitly closed the UI before the client was
    /// ready. This does not include tab switches or other implicit
    /// backgrounding events.
    Abandoned = 2,
    /// `kFailed`.
    Failed = 3,
    // kFailedLatency = 4 is obsolete (M159), and must not be reused.
}

impl GlicCuiOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Failed;
}

/// The virtual methods of `GlicCuiTracker` that subclasses override.
pub trait GlicCuiTrackerHooks<E> {
    /// `GetEventOutcome(event)`: the outcome that `event` gives, if any. The
    /// base class gives none.
    fn get_event_outcome(&self, _event: &E) -> Option<GlicCuiOutcome> {
        None
    }

    /// `GetHistogramMax()`: the largest latency of the histogram buckets. The
    /// buckets are not recorded by [`Histograms`], which keeps the samples.
    fn get_histogram_max(&self) -> TimeDelta {
        // The default is to be re-evaluated from metrics (crbug.com/524764084).
        TimeDelta::from_minutes(3)
    }
}

/// The hooks of the base class `GlicCuiTracker`.
#[derive(Debug, Clone, Copy, Default)]
pub struct BaseGlicCuiTrackerHooks;

impl<E> GlicCuiTrackerHooks<E> for BaseGlicCuiTrackerHooks {}

/// `GlicCuiTracker`.
pub struct GlicCuiTracker<E> {
    /// `metric_prefix_`.
    metric_prefix: &'static str,
    /// `start_time_`.
    start_time: TimeTicks,
    /// `is_resolved_`.
    is_resolved: bool,
    /// The overridden methods of a subclass.
    hooks: Box<dyn GlicCuiTrackerHooks<E>>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
}

impl<E> GlicCuiTracker<E> {
    /// `GlicCuiTracker(const char* metric_prefix)`, with the hooks of a
    /// subclass. The start time is the time of the construction.
    pub fn new_with_hooks(
        metric_prefix: &'static str,
        hooks: Box<dyn GlicCuiTrackerHooks<E>>,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let start_time = clock.now_ticks();
        Self {
            metric_prefix,
            start_time,
            is_resolved: false,
            hooks,
            histograms,
            clock,
        }
    }

    /// `GlicCuiTracker(const char* metric_prefix)` of the base class.
    pub fn new(metric_prefix: &'static str, histograms: Histograms, clock: Rc<dyn Clock>) -> Self {
        Self::new_with_hooks(
            metric_prefix,
            Box::new(BaseGlicCuiTrackerHooks),
            histograms,
            clock,
        )
    }

    /// `IsResolved()`.
    pub fn is_resolved(&self) -> bool {
        self.is_resolved
    }

    /// `GetMetricName()`: the prefix of the histogram names.
    pub fn get_metric_name(&self) -> &'static str {
        self.metric_prefix
    }

    /// `Resolve(reason)`: records the outcome once. A resolved tracker ignores
    /// later calls. The latency is recorded for every outcome except
    /// `UnknownCancel`, in milliseconds.
    pub fn resolve(&mut self, reason: GlicCuiOutcome) {
        if self.is_resolved {
            return;
        }
        self.is_resolved = true;
        let duration = self.clock.now_ticks() - self.start_time;
        let metric_prefix = self.get_metric_name();
        self.histograms.record(
            &format!("{metric_prefix}.Outcome"),
            i64::from(reason as i32),
        );
        if reason != GlicCuiOutcome::UnknownCancel {
            let reason_suffix = match reason {
                GlicCuiOutcome::Success => ".Success",
                GlicCuiOutcome::Abandoned => ".Abandoned",
                GlicCuiOutcome::Failed => ".Failed",
                // `default: break`: no suffix. Not reached for the values above.
                GlicCuiOutcome::UnknownCancel => "",
            };
            // `UmaHistogramCustomTimes` records the duration in milliseconds.
            let sample = duration.in_millis();
            self.histograms
                .record(&format!("{metric_prefix}.Latency"), sample);
            self.histograms
                .record(&format!("{metric_prefix}.Latency{reason_suffix}"), sample);
        }
    }

    /// `OnEvent(event)`: resolves with the outcome of `event`, if it has one.
    /// Returns whether the tracker is resolved.
    pub fn on_event(&mut self, event: &E) -> bool {
        if self.is_resolved {
            return true;
        }
        if let Some(outcome) = self.hooks.get_event_outcome(event) {
            self.resolve(outcome);
        }
        self.is_resolved
    }

    /// `GetHistogramMax()`, as given by the hooks.
    pub fn get_histogram_max(&self) -> TimeDelta {
        self.hooks.get_histogram_max()
    }
}

impl<E> Drop for GlicCuiTracker<E> {
    /// `~GlicCuiTracker()`: an unresolved tracker resolves as `UnknownCancel`.
    fn drop(&mut self) {
        if !self.is_resolved {
            self.resolve(GlicCuiOutcome::UnknownCancel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    /// The events of these tests. The enum of the real events is not in this
    /// slice.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum TestEvent {
        Nothing,
    }

    const PREFIX: &str = "Glic.TestCui";

    fn tracker(histograms: &Histograms, clock: &TestClock) -> GlicCuiTracker<TestEvent> {
        GlicCuiTracker::new(PREFIX, histograms.clone(), Rc::new(clock.clone()))
    }

    #[test]
    fn success_records_outcome_and_latency() {
        let histograms = Histograms::default();
        let clock = TestClock::default();
        {
            let mut tracker = tracker(&histograms, &clock);
            tracker.resolve(GlicCuiOutcome::Success);
        }
        assert_eq!(
            histograms.samples("Glic.TestCui.Outcome"),
            vec![GlicCuiOutcome::Success as i64]
        );
        assert_eq!(histograms.total("Glic.TestCui.Latency"), 1);
        assert_eq!(histograms.total("Glic.TestCui.Latency.Success"), 1);
    }

    #[test]
    fn slow_success_is_still_success() {
        let histograms = Histograms::default();
        let clock = TestClock::default();
        {
            let mut tracker = tracker(&histograms, &clock);
            clock.advance(TimeDelta::from_minutes(2));
            tracker.resolve(GlicCuiOutcome::Success);
        }
        assert_eq!(
            histograms.samples("Glic.TestCui.Outcome"),
            vec![GlicCuiOutcome::Success as i64]
        );
        assert_eq!(
            histograms.samples("Glic.TestCui.Latency.Success"),
            vec![TimeDelta::from_minutes(2).in_millis()]
        );
    }

    #[test]
    fn destroy_before_ready_records_unknown_cancel() {
        let histograms = Histograms::default();
        let clock = TestClock::default();
        {
            let _tracker = tracker(&histograms, &clock);
        }
        assert_eq!(
            histograms.samples("Glic.TestCui.Outcome"),
            vec![GlicCuiOutcome::UnknownCancel as i64]
        );
        assert_eq!(histograms.total("Glic.TestCui.Latency"), 0);
        assert_eq!(histograms.total("Glic.TestCui.Latency.UnknownCancel"), 0);
    }

    #[test]
    fn cancel_records_reason() {
        let histograms = Histograms::default();
        let clock = TestClock::default();
        {
            let mut tracker = tracker(&histograms, &clock);
            tracker.resolve(GlicCuiOutcome::Abandoned);
        }
        assert_eq!(
            histograms.samples("Glic.TestCui.Outcome"),
            vec![GlicCuiOutcome::Abandoned as i64]
        );
        assert_eq!(histograms.total("Glic.TestCui.Latency"), 1);
        assert_eq!(histograms.total("Glic.TestCui.Latency.Abandoned"), 1);
    }

    #[test]
    fn only_the_first_resolution_is_recorded() {
        let histograms = Histograms::default();
        let clock = TestClock::default();
        {
            let mut tracker = tracker(&histograms, &clock);
            tracker.resolve(GlicCuiOutcome::Failed);
            tracker.resolve(GlicCuiOutcome::Success);
        }
        assert_eq!(
            histograms.samples("Glic.TestCui.Outcome"),
            vec![GlicCuiOutcome::Failed as i64]
        );
        assert_eq!(histograms.total("Glic.TestCui.Latency"), 1);
        assert_eq!(histograms.total("Glic.TestCui.Latency.Failed"), 1);
        assert_eq!(histograms.total("Glic.TestCui.Latency.Success"), 0);
    }

    #[test]
    fn base_hooks_give_no_outcome_and_a_three_minute_maximum() {
        let histograms = Histograms::default();
        let clock = TestClock::default();
        let mut tracker = tracker(&histograms, &clock);
        assert!(!tracker.on_event(&TestEvent::Nothing));
        assert!(!tracker.is_resolved());
        assert_eq!(tracker.get_histogram_max(), TimeDelta::from_minutes(3));
        assert_eq!(tracker.get_metric_name(), PREFIX);
    }

    /// Hooks that resolve on every event, as a subclass does for the events it
    /// knows.
    struct ResolveOnEvent;

    impl GlicCuiTrackerHooks<TestEvent> for ResolveOnEvent {
        fn get_event_outcome(&self, _event: &TestEvent) -> Option<GlicCuiOutcome> {
            Some(GlicCuiOutcome::Success)
        }
    }

    #[test]
    fn an_event_with_an_outcome_resolves_the_tracker() {
        let histograms = Histograms::default();
        let clock = TestClock::default();
        let mut tracker = GlicCuiTracker::new_with_hooks(
            PREFIX,
            Box::new(ResolveOnEvent),
            histograms.clone(),
            Rc::new(clock.clone()),
        );
        assert!(tracker.on_event(&TestEvent::Nothing));
        assert!(tracker.is_resolved());
        assert_eq!(histograms.total("Glic.TestCui.Outcome"), 1);
        // A resolved tracker stays resolved and records nothing more.
        assert!(tracker.on_event(&TestEvent::Nothing));
        assert_eq!(histograms.total("Glic.TestCui.Outcome"), 1);
    }
}
