// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/memory_system/allocation_trace_recorder_statistics_reporter.h`
//! and `.cc`.
//!
//! The C++ runs the timer on a thread-pool sequence, and logs with `LOG`. Here
//! the timer is a task that repeats on the [`TaskQueue`] the caller gives, and
//! the log line goes to a sink that the caller gives. The text of the line is
//! the same.

use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

/// `base::debug::tracer::AllocationTraceRecorder::Statistics`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecorderStatistics {
    pub total_number_of_allocations: u64,
    pub total_number_of_collisions: u64,
}

/// The calls that the reporter makes on an `AllocationTraceRecorder`.
pub trait AllocationTraceRecorder {
    /// `AllocationTraceRecorder::GetRecorderStatistics()`.
    fn get_recorder_statistics(&self) -> RecorderStatistics;
}

/// `logging::LogSeverity`, for the sink of the log lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogSeverity {
    Verbose,
    Info,
    Warning,
    Error,
    Fatal,
}

/// Where the log lines go.
pub type LogSink = Rc<dyn Fn(LogSeverity, &str)>;

/// The state that the repeating task reads.
struct Tick {
    recorder: Rc<dyn AllocationTraceRecorder>,
    process_type: String,
    interval: TimeDelta,
    severity: LogSeverity,
    sink: LogSink,
    queue: TaskQueue,
}

/// `AllocationTraceRecorderStatisticsReporter::Core`: owns the timer. The
/// posted ticks hold only a `Weak` to the state, so the queue does not keep the
/// state alive. Dropping the core stops the reporting.
struct Core {
    /// Kept alive here: the posted ticks see it through a `Weak`.
    _tick: Rc<Tick>,
}

impl Core {
    /// `Core::Core`: starts the timer.
    fn new(
        queue: &TaskQueue,
        recorder: Rc<dyn AllocationTraceRecorder>,
        process_type: String,
        interval: TimeDelta,
        severity: LogSeverity,
        sink: LogSink,
    ) -> Self {
        let tick = Rc::new(Tick {
            recorder,
            process_type,
            interval,
            severity,
            sink,
            queue: queue.clone(),
        });
        schedule_tick(Rc::downgrade(&tick));
        Self { _tick: tick }
    }

    /// `Core::LogRecorderStatistics`: logs the statistics of `recorder`.
    fn log_recorder_statistics(
        recorder: &dyn AllocationTraceRecorder,
        process_type: &str,
        severity: LogSeverity,
        sink: &LogSink,
    ) {
        let recorder_stats = recorder.get_recorder_statistics();
        let collision_ratio = if recorder_stats.total_number_of_allocations != 0 {
            // `static_cast<float>` of the collisions, divided by the allocations.
            recorder_stats.total_number_of_collisions as f32
                / recorder_stats.total_number_of_allocations as f32
        } else {
            0.0
        };
        // `std::fixed` prints six decimals.
        let message = format!(
            "process-type={process_type}, number_of_allocations={}, \
             number_of_collisions={}, collision_ratio = {collision_ratio:.6}",
            recorder_stats.total_number_of_allocations, recorder_stats.total_number_of_collisions,
        );
        sink(severity, &message);
    }
}

/// Posts the next tick. The tick logs, then posts the one after it, until
/// the reporter is dropped. A tick whose state is gone does nothing.
fn schedule_tick(tick: Weak<Tick>) {
    let Some(state) = tick.upgrade() else {
        return;
    };
    let queue = state.queue.clone();
    let delay = state.interval;
    drop(state);
    let _ = queue.post_delayed(delay, move || {
        let Some(state) = tick.upgrade() else {
            return;
        };
        Core::log_recorder_statistics(
            state.recorder.as_ref(),
            &state.process_type,
            state.severity,
            &state.sink,
        );
        schedule_tick(Rc::downgrade(&state));
    });
}

/// `memory_system::internal::AllocationTraceRecorderStatisticsReporter`.
///
/// The recorder must stay alive while the reporter reports, as the C++ says.
#[derive(Default)]
pub struct AllocationTraceRecorderStatisticsReporter {
    core: Option<Core>,
}

impl AllocationTraceRecorderStatisticsReporter {
    /// Starts reporting the statistics of `recorder` on `queue` every
    /// `interval`. The log lines name `process_type`, and go to `sink` with
    /// `severity`.
    pub fn new(
        queue: &TaskQueue,
        recorder: Rc<dyn AllocationTraceRecorder>,
        process_type: &str,
        interval: TimeDelta,
        severity: LogSeverity,
        sink: LogSink,
    ) -> Self {
        Self {
            core: Some(Core::new(
                queue,
                recorder,
                process_type.to_owned(),
                interval,
                severity,
                sink,
            )),
        }
    }

    /// Whether the reporter is reporting.
    pub fn is_reporting(&self) -> bool {
        self.core.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FixedRecorder(RecorderStatistics);

    impl AllocationTraceRecorder for FixedRecorder {
        fn get_recorder_statistics(&self) -> RecorderStatistics {
            self.0
        }
    }

    fn collecting_sink() -> (LogSink, Rc<RefCell<Vec<String>>>) {
        let lines = Rc::new(RefCell::new(Vec::new()));
        let sink_lines = Rc::clone(&lines);
        let sink: LogSink = Rc::new(move |_severity, message: &str| {
            sink_lines.borrow_mut().push(message.to_owned());
        });
        (sink, lines)
    }

    #[test]
    fn log_line_has_ratio_with_six_decimals() {
        let (sink, lines) = collecting_sink();
        let recorder = FixedRecorder(RecorderStatistics {
            total_number_of_allocations: 3,
            total_number_of_collisions: 1,
        });
        Core::log_recorder_statistics(&recorder, "browser", LogSeverity::Info, &sink);
        assert_eq!(
            lines.borrow().as_slice(),
            [String::from(
                "process-type=browser, number_of_allocations=3, number_of_collisions=1, \
                 collision_ratio = 0.333333"
            )]
            .as_slice()
        );
    }

    #[test]
    fn empty_recorder_has_zero_ratio() {
        let (sink, lines) = collecting_sink();
        let recorder = FixedRecorder(RecorderStatistics::default());
        Core::log_recorder_statistics(&recorder, "gpu", LogSeverity::Warning, &sink);
        assert!(lines.borrow()[0].ends_with("collision_ratio = 0.000000"));
    }

    #[test]
    fn reports_every_interval_until_dropped() {
        let queue = TaskQueue::default();
        let (sink, lines) = collecting_sink();
        let recorder = Rc::new(FixedRecorder(RecorderStatistics {
            total_number_of_allocations: 2,
            total_number_of_collisions: 0,
        }));
        let reporter = AllocationTraceRecorderStatisticsReporter::new(
            &queue,
            recorder,
            "renderer",
            TimeDelta::from_secs(10),
            LogSeverity::Info,
            sink,
        );
        assert!(reporter.is_reporting());
        queue.fast_forward_by(TimeDelta::from_secs(25));
        assert_eq!(lines.borrow().len(), 2);
        drop(reporter);
        queue.fast_forward_by(TimeDelta::from_secs(50));
        assert_eq!(lines.borrow().len(), 2);
    }

    #[test]
    fn dropped_reporter_releases_the_recorder_while_a_tick_is_pending() {
        let queue = TaskQueue::default();
        let (sink, _lines) = collecting_sink();
        let recorder = Rc::new(FixedRecorder(RecorderStatistics::default()));
        let shared: Rc<dyn AllocationTraceRecorder> = recorder.clone();
        let reporter = AllocationTraceRecorderStatisticsReporter::new(
            &queue,
            shared,
            "gpu",
            TimeDelta::from_secs(10),
            LogSeverity::Info,
            sink,
        );
        assert_eq!(Rc::strong_count(&recorder), 2);
        drop(reporter);
        // The queue holds only a `Weak` to the state, so nothing is kept alive.
        assert_eq!(Rc::strong_count(&recorder), 1);
    }
}
