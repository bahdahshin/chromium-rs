// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/scheduler/begin_frame_tracker.h` and `.cc`.
//!
//! The C++ takes a `base::Location`. Here the caller passes the text that the
//! C++ builds with `Location::ToString()`, which is the only use of it.
//! `TimeTicks::Now()` is read from the `Clock` the caller gives.
//!
//! The trace events are not written: the crate has no tracing. The
//! `AsProtozeroInto` writer is a trait that the trace code implements.

use std::rc::Rc;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use components_viz_s2::begin_frame_args::{
    BeginFrameArgs, BeginFrameArgsV2Writer, EventContextInterner,
};

/// `BeginImplFrameArgsV2::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeginImplFrameState {
    BeginFrameFinished,
    BeginFrameUsing,
}

/// The setters of `BeginImplFrameArgsV2::Timestamps` that `AsProtozeroInto`
/// calls. Perfetto is in no crate, so the trace writer implements this.
pub trait BeginImplFrameTimestampsWriter {
    fn set_interval_delta(&mut self, value: i64);
    fn set_now_to_deadline_delta(&mut self, value: i64);
    fn set_frame_time_to_now_delta(&mut self, value: i64);
    fn set_frame_time_to_deadline_delta(&mut self, value: i64);
    fn set_now(&mut self, value: i64);
    fn set_frame_time(&mut self, value: i64);
    fn set_deadline(&mut self, value: i64);
}

/// The setters of `perfetto::protos::pbzero::BeginImplFrameArgsV2` that
/// `AsProtozeroInto` calls.
pub trait BeginImplFrameArgsV2StateWriter {
    fn set_updated_at_us(&mut self, value: i64);
    fn set_finished_at_us(&mut self, value: i64);
    fn set_state(&mut self, value: BeginImplFrameState);
    fn set_current_args(&mut self) -> &mut dyn BeginFrameArgsV2Writer;
    fn set_last_args(&mut self) -> &mut dyn BeginFrameArgsV2Writer;
    fn set_timestamps_in_us(&mut self) -> &mut dyn BeginImplFrameTimestampsWriter;
}

/// `cc::BeginFrameTracker`: keeps the BeginFrameArgs of one stage of the
/// scheduler between `start` and `finish`.
pub struct BeginFrameTracker {
    location_string: String,
    clock: Rc<dyn Clock>,
    current_updated_at: TimeTicks,
    current_args: BeginFrameArgs,
    current_finished_at: TimeTicks,
}

impl BeginFrameTracker {
    /// `BeginFrameTracker(location)`. `location` is the text of the C++
    /// `base::Location`. The tracker starts out finished.
    pub fn new(location: &str, clock: Rc<dyn Clock>) -> Self {
        Self {
            location_string: location.to_string(),
            clock,
            current_updated_at: TimeTicks::default(),
            current_args: BeginFrameArgs::new(),
            current_finished_at: TimeTicks::default() + TimeDelta::from_micros(-1),
        }
    }

    /// `Start`. Must only be called after finishing the previous BFA.
    pub fn start(&mut self, new_args: &BeginFrameArgs) {
        debug_assert!(new_args.is_valid());
        debug_assert!(self.current_args.frame_time <= new_args.frame_time);
        debug_assert!(
            self.has_finished(),
            "Tried to start a new frame before finishing an existing frame."
        );
        self.current_updated_at = self.clock.now_ticks();
        self.current_args = new_args.clone();
        self.current_finished_at = TimeTicks::default();
    }

    /// `Finish`. Must only be called while still using a BFA.
    pub fn finish(&mut self) {
        debug_assert!(
            !self.has_finished(),
            "Tried to finish an already finished frame"
        );
        self.current_finished_at = self.clock.now_ticks();
    }

    /// `Current`. Must only be called between `start` and `finish`.
    pub fn current(&self) -> &BeginFrameArgs {
        debug_assert!(
            !self.has_finished(),
            "Tried to use viz::BeginFrameArgs after marking the frame finished."
        );
        debug_assert!(
            self.current_args.is_valid(),
            "Tried to use viz::BeginFrameArgs before starting a frame!"
        );
        &self.current_args
    }

    /// `Last`. Must only be called when not between `start` and `finish`.
    pub fn last(&self) -> &BeginFrameArgs {
        debug_assert!(
            self.current_args.is_valid(),
            "Tried to use last viz::BeginFrameArgs before starting a frame!"
        );
        debug_assert!(
            self.has_finished(),
            "Tried to use last viz::BeginFrameArgs before the frame is finished."
        );
        &self.current_args
    }

    /// `HasLast`.
    pub fn has_last(&self) -> bool {
        debug_assert!(
            self.has_finished(),
            "Tried to use last viz::BeginFrameArgs before the frame is finished."
        );
        self.current_args.is_valid()
    }

    /// `Interval`: the interval of the current BFA, or the default interval
    /// when it is shorter than one millisecond.
    pub fn interval(&self) -> TimeDelta {
        let mut interval = self.current_args.interval;
        // Normal interval will be ~16ms, 200Hz (5ms) screens are the fastest
        // easily available so anything less than that is likely an error.
        if interval < TimeDelta::from_millis(1) {
            interval = BeginFrameArgs::default_interval();
        }
        interval
    }

    /// `AsProtozeroInto`: writes the tracker state into the trace.
    pub fn as_protozero_into(
        &self,
        ctx: &mut dyn EventContextInterner,
        now: TimeTicks,
        state: &mut dyn BeginImplFrameArgsV2StateWriter,
    ) {
        state.set_updated_at_us(self.current_updated_at.since_origin().in_micros());
        state.set_finished_at_us(self.current_finished_at.since_origin().in_micros());
        if self.has_finished() {
            state.set_state(BeginImplFrameState::BeginFrameFinished);
            self.current_args
                .as_protozero_into(ctx, state.set_current_args());
        } else {
            state.set_state(BeginImplFrameState::BeginFrameUsing);
            self.current_args
                .as_protozero_into(ctx, state.set_last_args());
        }

        let frame_time = self.current_args.frame_time;
        let deadline = self.current_args.deadline;
        let interval = self.current_args.interval;
        let timestamps = state.set_timestamps_in_us();
        timestamps.set_interval_delta(interval.in_micros());
        timestamps
            .set_now_to_deadline_delta((deadline.since_origin() - now.since_origin()).in_micros());
        timestamps.set_frame_time_to_now_delta(
            (now.since_origin() - frame_time.since_origin()).in_micros(),
        );
        timestamps.set_frame_time_to_deadline_delta(
            (deadline.since_origin() - frame_time.since_origin()).in_micros(),
        );
        timestamps.set_now(now.since_origin().in_micros());
        timestamps.set_frame_time(frame_time.since_origin().in_micros());
        timestamps.set_deadline(deadline.since_origin().in_micros());
    }

    /// `DangerousMethodHasStarted`.
    pub fn dangerous_method_has_started(&self) -> bool {
        !self.current_updated_at.is_null()
    }

    /// `DangerousMethodHasFinished`.
    pub fn dangerous_method_has_finished(&self) -> bool {
        self.has_finished()
    }

    /// `DangerousMethodCurrentOrLast`.
    pub fn dangerous_method_current_or_last(&self) -> &BeginFrameArgs {
        if !self.has_finished() {
            self.current()
        } else {
            self.last()
        }
    }

    /// `HasFinished`: true when not between `start` and `finish`.
    fn has_finished(&self) -> bool {
        !self.current_finished_at.is_null()
    }

    /// The location text given to `new`.
    pub fn location_string(&self) -> &str {
        &self.location_string
    }
}

#[cfg(test)]
mod tests {
    use super::BeginFrameTracker;
    use chromium_base::time::{Clock, TestClock, TimeDelta, TimeTicks};
    use components_viz_s2::begin_frame_args::BeginFrameArgs;
    use std::rc::Rc;

    fn args_at(frame_time: TimeTicks, interval: TimeDelta) -> BeginFrameArgs {
        let mut args = BeginFrameArgs::new();
        args.frame_time = frame_time;
        args.deadline = frame_time + interval;
        args.interval = interval;
        args
    }

    #[test]
    fn starts_finished_with_no_last_args() {
        let clock = TestClock::default();
        let tracker = BeginFrameTracker::new("here", Rc::new(clock));
        assert!(tracker.dangerous_method_has_finished());
        assert!(!tracker.dangerous_method_has_started());
        assert_eq!("here", tracker.location_string());
        assert!(!tracker.has_last());
    }

    #[test]
    fn start_finish_and_last() {
        let clock = TestClock::default();
        let mut tracker = BeginFrameTracker::new("loc", Rc::new(clock.clone()));
        let base = clock.now_ticks();
        let interval = TimeDelta::from_millis(16);
        let args = args_at(base, interval);
        tracker.start(&args);
        assert!(tracker.dangerous_method_has_started());
        assert!(!tracker.dangerous_method_has_finished());
        assert_eq!(&args, tracker.current());
        assert_eq!(interval, tracker.interval());
        tracker.finish();
        assert!(tracker.dangerous_method_has_finished());
        assert!(tracker.has_last());
        assert_eq!(&args, tracker.last());
        assert_eq!(&args, tracker.dangerous_method_current_or_last());
    }

    #[test]
    fn interval_below_one_millisecond_uses_the_default() {
        let clock = TestClock::default();
        let mut tracker = BeginFrameTracker::new("loc", Rc::new(clock.clone()));
        let base = clock.now_ticks();
        tracker.start(&args_at(base, TimeDelta::from_micros(500)));
        assert_eq!(BeginFrameArgs::default_interval(), tracker.interval());
    }
}
