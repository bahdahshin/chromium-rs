// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/service/display_embedder/vsync_parameter_listener.h` and `.cc`.
//!
//! The C++ class forwards the vsync parameters to a mojo remote. The
//! `VSyncParameterObserver` interface is not in `chromium-mojom`, so it is the
//! trait [`VSyncParameterObserver`] here. `None` stands for the `NullRemote`
//! of the C++ tests, which drops the updates.

use chromium_base::time::{TimeDelta, TimeTicks};

/// The observer of the vsync parameters: the mojom interface
/// `viz::mojom::VSyncParameterObserver`.
pub trait VSyncParameterObserver {
    /// `OnUpdateVSyncParameters(timebase, interval)`.
    fn on_update_vsync_parameters(&self, timebase: TimeTicks, interval: TimeDelta);
}

/// Sends vsync parameters to an observer, skipping the updates that do not
/// change the phase of the display.
pub struct VSyncParameterListener {
    /// `None` is a null remote: updates are not sent.
    observer: Option<Box<dyn VSyncParameterObserver>>,
    last_interval: TimeDelta,
    last_offset: TimeDelta,
}

/// `VSyncParameterListener::kMaxTimebaseSkew`.
pub const MAX_TIMEBASE_SKEW: TimeDelta = TimeDelta::from_micros(25);

impl VSyncParameterListener {
    /// `VSyncParameterListener(observer)`.
    pub fn new(observer: Option<Box<dyn VSyncParameterObserver>>) -> Self {
        Self {
            observer,
            last_interval: TimeDelta::default(),
            last_offset: TimeDelta::default(),
        }
    }

    /// `OnVSyncParametersUpdated(timebase, interval)`.
    pub fn on_vsync_parameters_updated(&mut self, timebase: TimeTicks, interval: TimeDelta) {
        if self.should_send_update(timebase, interval) {
            if let Some(observer) = &self.observer {
                observer.on_update_vsync_parameters(timebase, interval);
            }
        }
    }

    /// `ShouldSendUpdate(timebase, interval)`: records the timebase and the
    /// interval when it returns true.
    pub(crate) fn should_send_update(&mut self, timebase: TimeTicks, interval: TimeDelta) -> bool {
        let interval_us = interval.in_micros();
        // Ignore updates with interval 0.
        if interval_us == 0 {
            return false;
        }

        // Calculate an offset for the current timebase compared to the interval.
        // The remainder keeps the sign of the dividend, as in C++.
        let offset = TimeDelta::from_micros(
            timebase
                .since_origin()
                .in_micros()
                .wrapping_rem(interval_us),
        );

        // Always send updates if the interval changed.
        if self.last_interval == interval {
            let mut offset_delta =
                TimeDelta::from_micros((offset - self.last_offset).in_micros().saturating_abs());

            // Take into account modulus wrap around near multiples of interval. For
            // example, if interval=100us then timebase=1099us produces offset=99us
            // while timebase=1101us produces offset=1us. The difference in offsets
            // should be 2us instead of 98us.
            if offset_delta.in_micros() > interval_us / 2 {
                offset_delta = TimeDelta::from_micros(interval_us - offset_delta.in_micros());
            }

            // The interval is the same and skew is small, so don't send an update.
            if offset_delta < MAX_TIMEBASE_SKEW {
                return false;
            }
        }

        self.last_offset = offset;
        self.last_interval = interval;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// `VSyncParameterListenerTestRunner`.
    struct TestRunner {
        interval: TimeDelta,
        timebase: TimeTicks,
    }

    impl TestRunner {
        fn new(interval_us: i64, timebase_us: i64) -> Self {
            Self {
                interval: TimeDelta::from_micros(interval_us),
                timebase: TimeTicks::default() + TimeDelta::from_micros(timebase_us),
            }
        }

        fn run_tests(&self) {
            let interval_us = self.interval.in_micros();
            let half_interval_us = interval_us / 2;
            let max_timebase_skew_us = MAX_TIMEBASE_SKEW.in_micros();

            // Timebase values very near the last timebase. Don't send an update.
            assert!(!self.will_send_update(max_timebase_skew_us - 1));
            assert!(!self.will_send_update(-1));
            assert!(!self.will_send_update(0));
            assert!(!self.will_send_update(1));
            assert!(!self.will_send_update(max_timebase_skew_us - 1));

            // Timebase values in between intervals. Send an update.
            assert!(self.will_send_update(max_timebase_skew_us));
            assert!(self.will_send_update(half_interval_us - 10));
            assert!(self.will_send_update(half_interval_us));
            assert!(self.will_send_update(half_interval_us + 10));
            assert!(self.will_send_update(interval_us - max_timebase_skew_us));

            // Timebase is near last timebase + interval. Don't send an update.
            assert!(!self.will_send_update(interval_us - max_timebase_skew_us + 1));
            assert!(!self.will_send_update(interval_us - 1));
            assert!(!self.will_send_update(interval_us));
            assert!(!self.will_send_update(interval_us + 1));
            assert!(!self.will_send_update(interval_us + max_timebase_skew_us - 1));

            // Timebase values in between intervals but further away. Send an update.
            assert!(self.will_send_update(interval_us + max_timebase_skew_us));
            assert!(self.will_send_update(interval_us + half_interval_us));
            assert!(self.will_send_update(2 * interval_us - max_timebase_skew_us));
            assert!(self.will_send_update(2 * interval_us + max_timebase_skew_us));
        }

        /// Checks if the listener will send an update when it sees `timebase` and
        /// then `timebase` + `timebase_difference_us`.
        fn will_send_update(&self, timebase_difference_us: i64) -> bool {
            let mut listener = VSyncParameterListener::new(None);
            assert!(listener.should_send_update(self.timebase, self.interval));
            listener.should_send_update(
                self.timebase + TimeDelta::from_micros(timebase_difference_us),
                self.interval,
            )
        }
    }

    #[test]
    fn timebase_multiple_of_interval() {
        let interval: i64 = 16671;
        let timebase = interval * 100;
        TestRunner::new(interval, timebase).run_tests();
    }

    #[test]
    fn timebase_not_near_interval() {
        let interval: i64 = 16671;
        let timebase = (interval * 100) + (interval / 2);
        TestRunner::new(interval, timebase).run_tests();
    }

    struct RecordingObserver {
        updates: Rc<RefCell<Vec<(TimeTicks, TimeDelta)>>>,
    }

    impl VSyncParameterObserver for RecordingObserver {
        fn on_update_vsync_parameters(&self, timebase: TimeTicks, interval: TimeDelta) {
            self.updates.borrow_mut().push((timebase, interval));
        }
    }

    #[test]
    fn sends_only_the_updates_that_are_sent_by_should_send_update() {
        let updates = Rc::new(RefCell::new(Vec::new()));
        let mut listener = VSyncParameterListener::new(Some(Box::new(RecordingObserver {
            updates: Rc::clone(&updates),
        })));
        let interval = TimeDelta::from_micros(16_671);
        let timebase = TimeTicks::default() + TimeDelta::from_micros(16_671 * 100);
        listener.on_vsync_parameters_updated(timebase, interval);
        // Same phase: not sent.
        listener.on_vsync_parameters_updated(timebase, interval);
        // Zero interval: not sent.
        listener.on_vsync_parameters_updated(timebase, TimeDelta::default());
        assert_eq!(1, updates.borrow().len());
    }
}
