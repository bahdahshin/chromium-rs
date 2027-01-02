// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/metrics/pressure/pressure_metrics_reporter.{h,cc}`.
//!
//! The C++ worker is owned by a `base::SequenceBound` on a thread-pool sequence,
//! registers itself as a `TraceSessionObserver`, and runs two repeating timers.
//! Here those are small traits: [`TraceSession`] is the tracing system (observer
//! list, category state and counters), [`RepeatingTimer`] is the timer, and
//! [`SequenceBound`] keeps the worker on a [`TaskQueue`] that the caller runs.
//! [`TaskQueueTimer`] and [`SequenceBound`] are built on the task queue of
//! `chromium_base`. The constants, the order of the steps and the decisions are
//! those of the C++.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

use crate::pressure_metrics::{PressureMetrics, TraceCounter, TRACE_CATEGORY_FOR_PRESSURE_EVENTS};

/// `kCPUPressureHistogramName`.
pub const CPU_PRESSURE_HISTOGRAM_NAME: &str = "System.Pressure.CPU";
/// `kIOPressureHistogramName`.
pub const IO_PRESSURE_HISTOGRAM_NAME: &str = "System.Pressure.IO";
/// `kMemoryPressureHistogramName`.
pub const MEMORY_PRESSURE_HISTOGRAM_NAME: &str = "System.Pressure.Memory";

/// `kCPUPressureFilePath`.
pub const CPU_PRESSURE_FILE_PATH: &str = "/proc/pressure/cpu";
/// `kIOPressureFilePath`.
pub const IO_PRESSURE_FILE_PATH: &str = "/proc/pressure/io";
/// `kMemoryPressureFilePath`.
pub const MEMORY_PRESSURE_FILE_PATH: &str = "/proc/pressure/memory";

/// `kDelayBetweenSamples`: the UMA sampling interval.
pub const DELAY_BETWEEN_SAMPLES: Duration = Duration::from_secs(10 * 60);
/// `kDelayBetweenTracingSamples`: the trace counter sampling interval.
pub const DELAY_BETWEEN_TRACING_SAMPLES: Duration = Duration::from_secs(1);

/// `base::trace_event::TraceSessionObserver`: told when a tracing session starts.
pub trait TraceSessionObserver {
    /// `OnStart()`. The C++ argument, `perfetto::DataSourceBase::StartArgs`, is
    /// not used by the worker, so it is left out.
    fn on_start(&self);
}

/// The tracing system as the worker uses it.
pub trait TraceSession {
    /// `TraceSessionObserverList`. The observers are held weakly: an observer
    /// that has been dropped is no longer called, which is how a worker that is
    /// gone unregisters itself.
    fn observers(&self) -> &ObserverList<dyn TraceSessionObserver>;
    /// `TRACE_EVENT_CATEGORY_ENABLED(category)`.
    fn is_category_enabled(&self, category: &str) -> bool;
    /// `TRACE_COUNTER1`: emits one counter.
    fn emit_counter(&self, counter: &TraceCounter);
}

/// `base::RepeatingTimer`: calls a task every `delay` until it is stopped.
pub trait RepeatingTimer {
    /// Starts the timer, which first calls `task` after `delay`. A timer that is
    /// running is stopped first.
    fn start(&self, delay: TimeDelta, task: Rc<dyn Fn()>);
    /// Stops the timer. A task that is running is not called again.
    fn stop(&self);
    /// True while the timer is started, also while its task is running.
    fn is_running(&self) -> bool;
}

/// Converts a C++ `base::TimeDelta` constant, given as a `Duration`.
fn to_time_delta(delay: Duration) -> TimeDelta {
    TimeDelta::from_micros(i64::try_from(delay.as_micros()).unwrap_or(i64::MAX))
}

struct TimerState {
    queue: TaskQueue,
    delay: Cell<TimeDelta>,
    task: RefCell<Option<Rc<dyn Fn()>>>,
    pending: Cell<Option<TaskId>>,
}

/// A [`RepeatingTimer`] that posts its calls to a [`TaskQueue`]. It is stopped
/// when it is dropped, as the C++ timer is.
pub struct TaskQueueTimer(Rc<TimerState>);

impl TaskQueueTimer {
    /// A timer that is not running, which posts to `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self(Rc::new(TimerState {
            queue,
            delay: Cell::new(TimeDelta::ZERO),
            task: RefCell::new(None),
            pending: Cell::new(None),
        }))
    }
}

/// Posts the next call of a running timer.
fn schedule(state: &Rc<TimerState>) {
    let weak = Rc::downgrade(state);
    let id = state
        .queue
        .post_delayed(state.delay.get(), move || fire(&weak));
    state.pending.set(Some(id));
}

/// Runs the task of a timer that is due, and posts the next call while it runs.
fn fire(weak: &Weak<TimerState>) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    state.pending.set(None);
    // The borrow ends before the task runs, since the task may stop the timer.
    let task = state.task.borrow().clone();
    let Some(task) = task else {
        return;
    };
    task();
    // A task that started the timer again has already posted the next call.
    if state.task.borrow().is_some() && state.pending.get().is_none() {
        schedule(&state);
    }
}

impl RepeatingTimer for TaskQueueTimer {
    fn start(&self, delay: TimeDelta, task: Rc<dyn Fn()>) {
        self.stop();
        self.0.delay.set(delay);
        *self.0.task.borrow_mut() = Some(task);
        schedule(&self.0);
    }

    fn stop(&self) {
        // The task is dropped after the borrow ends.
        let task = self.0.task.borrow_mut().take();
        drop(task);
        if let Some(id) = self.0.pending.take() {
            self.0.queue.cancel(id);
        }
    }

    fn is_running(&self) -> bool {
        self.0.task.borrow().is_some()
    }
}

impl Drop for TaskQueueTimer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// `base::SequenceBound<T>`: `T` is made on a sequence, here a [`TaskQueue`],
/// and the calls on it are posted to that sequence. Dropping the bound posts the
/// destruction of `T` to the same sequence, as the C++ does.
///
/// `T` is cloned out of the slot for each call, so `T` is a handle, such as an
/// `Rc`.
pub struct SequenceBound<T: Clone + 'static> {
    queue: TaskQueue,
    slot: Rc<RefCell<Option<T>>>,
}

impl<T: Clone + 'static> SequenceBound<T> {
    /// Posts `make` to `queue`. The value exists once the queue has run that
    /// task, and calls posted later run after it.
    pub fn new(queue: TaskQueue, make: impl FnOnce() -> T + 'static) -> Self {
        let slot = Rc::new(RefCell::new(None));
        let target = Rc::clone(&slot);
        queue.post(move || {
            let made = make();
            *target.borrow_mut() = Some(made);
        });
        Self { queue, slot }
    }

    /// Posts `call` to the sequence, which calls it with the value. Calls are
    /// run in the order they were posted.
    pub fn post(&self, call: impl FnOnce(&T) + 'static) {
        let slot = Rc::clone(&self.slot);
        self.queue.post(move || {
            let target = slot.borrow().clone();
            if let Some(target) = target {
                call(&target);
            }
        });
    }
}

impl<T: Clone + 'static> Drop for SequenceBound<T> {
    fn drop(&mut self) {
        let slot = Rc::clone(&self.slot);
        self.queue.post(move || {
            // The value is dropped after the borrow ends.
            let taken = slot.borrow_mut().take();
            drop(taken);
        });
    }
}

/// The state that the worker needs to sample while it runs.
struct Sampling {
    trace: Rc<dyn TraceSession>,
    histograms: Histograms,
    metrics_sampling_timer: TaskQueueTimer,
    tracing_sampling_timer: TaskQueueTimer,
    /// The worker itself, weakly, for the timer tasks.
    this: Weak<PressureMetricsWorker>,
}

/// `PressureMetricsWorker`: reads the pressure files, reports them to UMA every
/// [`DELAY_BETWEEN_SAMPLES`], and emits trace counters every
/// [`DELAY_BETWEEN_TRACING_SAMPLES`] while the `resources` category is enabled.
pub struct PressureMetricsWorker {
    pressure_metrics: Vec<PressureMetrics>,
    /// None for a worker made by [`PressureMetricsWorker::new`], which only has
    /// the decisions and the sampling methods, and no timers or tracing.
    sampling: Option<Sampling>,
}

impl fmt::Debug for PressureMetricsWorker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PressureMetricsWorker")
            .field("pressure_metrics", &self.pressure_metrics)
            .finish_non_exhaustive()
    }
}

/// The three pressure files that the C++ worker reads, in the same order.
pub fn default_pressure_metrics() -> Vec<PressureMetrics> {
    vec![
        PressureMetrics::new(
            CPU_PRESSURE_HISTOGRAM_NAME,
            PathBuf::from(CPU_PRESSURE_FILE_PATH),
        ),
        PressureMetrics::new(
            IO_PRESSURE_HISTOGRAM_NAME,
            PathBuf::from(IO_PRESSURE_FILE_PATH),
        ),
        PressureMetrics::new(
            MEMORY_PRESSURE_HISTOGRAM_NAME,
            PathBuf::from(MEMORY_PRESSURE_FILE_PATH),
        ),
    ]
}

impl PressureMetricsWorker {
    /// A worker for `pressure_metrics` with no timers and no tracing. It has the
    /// decisions and the sampling methods of the C++ worker, which the caller
    /// runs.
    pub fn new(pressure_metrics: Vec<PressureMetrics>) -> Self {
        Self {
            pressure_metrics,
            sampling: None,
        }
    }

    /// `PressureMetricsWorker()`, run on `queue`. Registers the worker as an
    /// observer of `trace`, starts the UMA timer, then calls `OnStart` in case
    /// tracing was already enabled before the observer was registered.
    pub fn start(
        queue: &TaskQueue,
        trace: Rc<dyn TraceSession>,
        histograms: Histograms,
        pressure_metrics: Vec<PressureMetrics>,
    ) -> Rc<Self> {
        let worker = Rc::new_cyclic(|this| Self {
            pressure_metrics,
            sampling: Some(Sampling {
                trace: Rc::clone(&trace),
                histograms,
                metrics_sampling_timer: TaskQueueTimer::new(queue.clone()),
                tracing_sampling_timer: TaskQueueTimer::new(queue.clone()),
                this: this.clone(),
            }),
        });
        let observer: Rc<dyn TraceSessionObserver> = worker.clone();
        trace.observers().add(&observer);
        drop(observer);
        if let Some(sampling) = &worker.sampling {
            let this = Weak::clone(&sampling.this);
            sampling.metrics_sampling_timer.start(
                to_time_delta(DELAY_BETWEEN_SAMPLES),
                Rc::new(move || {
                    if let Some(worker) = this.upgrade() {
                        worker.sample_uma();
                    }
                }),
            );
        }
        TraceSessionObserver::on_start(worker.as_ref());
        worker
    }

    /// `OnStart()`'s decision: returns true if the tracing sampling should start
    /// now. It does not start when it is already running, or when the `resources`
    /// category is not enabled.
    pub fn on_start(tracing_sampling_running: bool, resources_category_enabled: bool) -> bool {
        !tracing_sampling_running && resources_category_enabled
    }

    /// `ReadAndEmitCounters()`. Returns `None` when the `resources` category is no
    /// longer enabled, which tells the caller to stop the tracing timer. Otherwise
    /// returns a counter for each file that could be read.
    pub fn read_and_emit_counters(
        &self,
        resources_category_enabled: bool,
    ) -> Option<Vec<TraceCounter>> {
        if !resources_category_enabled {
            return None;
        }
        Some(
            self.pressure_metrics
                .iter()
                .filter_map(|metric| {
                    metric
                        .collect_current_pressure()
                        .map(|sample| metric.emit_counters(&sample))
                })
                .collect(),
        )
    }

    /// `ReadAndEmitUMA()`: reports each file that could be read to UMA.
    pub fn read_and_emit_uma(&self, histograms: &Histograms) {
        for metric in &self.pressure_metrics {
            if let Some(sample) = metric.collect_current_pressure() {
                metric.report_to_uma(&sample, histograms);
            }
        }
    }

    /// The timer task of the UMA sampling.
    fn sample_uma(&self) {
        if let Some(sampling) = &self.sampling {
            self.read_and_emit_uma(&sampling.histograms);
        }
    }

    /// The timer task of the tracing sampling. Stops the timer when the category
    /// is disabled, and otherwise emits the counters.
    fn sample_tracing(&self) {
        let Some(sampling) = &self.sampling else {
            return;
        };
        let enabled = sampling
            .trace
            .is_category_enabled(TRACE_CATEGORY_FOR_PRESSURE_EVENTS);
        match self.read_and_emit_counters(enabled) {
            None => sampling.tracing_sampling_timer.stop(),
            Some(counters) => {
                for counter in &counters {
                    sampling.trace.emit_counter(counter);
                }
            }
        }
    }

    /// The timers of the worker, for tests.
    #[cfg(test)]
    fn tracing_timer_running(&self) -> bool {
        self.sampling
            .as_ref()
            .is_some_and(|sampling| sampling.tracing_sampling_timer.is_running())
    }

    /// The UMA timer of the worker, for tests.
    #[cfg(test)]
    fn uma_timer_running(&self) -> bool {
        self.sampling
            .as_ref()
            .is_some_and(|sampling| sampling.metrics_sampling_timer.is_running())
    }
}

impl TraceSessionObserver for PressureMetricsWorker {
    /// `OnStart()`: starts the tracing sampling if it is not running and the
    /// `resources` category is enabled.
    fn on_start(&self) {
        let Some(sampling) = &self.sampling else {
            return;
        };
        let running = sampling.tracing_sampling_timer.is_running();
        let enabled = sampling
            .trace
            .is_category_enabled(TRACE_CATEGORY_FOR_PRESSURE_EVENTS);
        if Self::on_start(running, enabled) {
            let this = Weak::clone(&sampling.this);
            sampling.tracing_sampling_timer.start(
                to_time_delta(DELAY_BETWEEN_TRACING_SAMPLES),
                Rc::new(move || {
                    if let Some(worker) = this.upgrade() {
                        worker.sample_tracing();
                    }
                }),
            );
        }
    }
}

/// `PressureMetricsReporter`: owns the worker, which is made and used on the
/// worker sequence. Dropping the reporter destroys the worker on that sequence.
pub struct PressureMetricsReporter {
    worker: SequenceBound<Rc<PressureMetricsWorker>>,
}

impl PressureMetricsReporter {
    /// `PressureMetricsReporter()`. The C++ makes a sequenced task runner on the
    /// thread pool. Here the worker sequence is `queue`, which the caller runs.
    /// The worker is made when `queue` runs its first task.
    pub fn new(queue: TaskQueue, trace: Rc<dyn TraceSession>, histograms: Histograms) -> Self {
        let worker_queue = queue.clone();
        Self {
            worker: SequenceBound::new(queue, move || {
                PressureMetricsWorker::start(
                    &worker_queue,
                    trace,
                    histograms,
                    default_pressure_metrics(),
                )
            }),
        }
    }

    /// Runs `call` on the worker sequence, after the calls that were posted
    /// before it.
    pub fn post_to_worker(&self, call: impl FnOnce(&PressureMetricsWorker) + 'static) {
        self.worker
            .post(move |worker: &Rc<PressureMetricsWorker>| call(worker.as_ref()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tracing system whose `resources` category is switched by the test.
    #[derive(Default)]
    struct FakeTrace {
        observers: ObserverList<dyn TraceSessionObserver>,
        enabled: Cell<bool>,
        counters: RefCell<Vec<TraceCounter>>,
    }

    impl TraceSession for FakeTrace {
        fn observers(&self) -> &ObserverList<dyn TraceSessionObserver> {
            &self.observers
        }

        fn is_category_enabled(&self, category: &str) -> bool {
            self.enabled.get() && category == TRACE_CATEGORY_FOR_PRESSURE_EVENTS
        }

        fn emit_counter(&self, counter: &TraceCounter) {
            self.counters.borrow_mut().push(counter.clone());
        }
    }

    /// A file in a fresh directory, which the test removes at the end.
    struct TempFile {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TempFile {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "pressure-reporter-{}-{}",
                std::process::id(),
                name
            ));
            let _ = std::fs::remove_dir_all(&dir);
            assert!(std::fs::create_dir_all(&dir).is_ok());
            let path = dir.join("cpu");
            assert!(std::fs::write(
                &path,
                b"some avg10=0.12 avg60=0.00 avg300=0.00 total=123456\n\
                  full avg10=0.01 avg60=0.00 avg300=0.00 total=776655\n",
            )
            .is_ok());
            Self { dir, path }
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    const READABLE_HISTOGRAM_NAME: &str = "System.Pressure.Test";

    fn readable_metrics(file: &TempFile) -> Vec<PressureMetrics> {
        vec![PressureMetrics::new(
            READABLE_HISTOGRAM_NAME,
            file.path.clone(),
        )]
    }

    #[test]
    fn on_start_only_starts_the_tracing_sampling_once() {
        assert!(PressureMetricsWorker::on_start(false, true));
        assert!(!PressureMetricsWorker::on_start(true, true));
        assert!(!PressureMetricsWorker::on_start(false, false));
    }

    #[test]
    fn counters_stop_when_the_category_is_disabled() {
        let worker = PressureMetricsWorker::new(Vec::new());
        assert_eq!(worker.read_and_emit_counters(false), None);
        assert_eq!(worker.read_and_emit_counters(true), Some(Vec::new()));
    }

    #[test]
    fn default_metrics_cover_the_three_files() {
        let metrics = default_pressure_metrics();
        let names: Vec<&str> = metrics.iter().map(|m| m.histogram_name()).collect();
        assert_eq!(
            names,
            [
                CPU_PRESSURE_HISTOGRAM_NAME,
                IO_PRESSURE_HISTOGRAM_NAME,
                MEMORY_PRESSURE_HISTOGRAM_NAME
            ]
        );
    }

    #[test]
    fn uma_skips_unreadable_files() {
        let worker = PressureMetricsWorker::new(vec![PressureMetrics::new(
            "System.Pressure.Test",
            PathBuf::from("/nonexistent/pressure/file"),
        )]);
        let histograms = Histograms::default();
        worker.read_and_emit_uma(&histograms);
        assert_eq!(histograms.total("System.Pressure.Test"), 0);
    }

    #[test]
    fn start_begins_tracing_when_the_category_is_enabled() {
        let queue = TaskQueue::default();
        let trace = Rc::new(FakeTrace::default());
        trace.enabled.set(true);
        let worker =
            PressureMetricsWorker::start(&queue, trace.clone(), Histograms::default(), Vec::new());
        assert!(worker.tracing_timer_running());
        assert!(worker.uma_timer_running());
    }

    #[test]
    fn start_does_not_begin_tracing_when_the_category_is_disabled() {
        let queue = TaskQueue::default();
        let trace = Rc::new(FakeTrace::default());
        let worker =
            PressureMetricsWorker::start(&queue, trace.clone(), Histograms::default(), Vec::new());
        assert!(!worker.tracing_timer_running());
        assert!(worker.uma_timer_running());
    }

    #[test]
    fn observer_start_begins_tracing_and_does_not_restart_it() {
        let file = TempFile::new("observer-start");
        let queue = TaskQueue::default();
        let trace = Rc::new(FakeTrace::default());
        let worker = PressureMetricsWorker::start(
            &queue,
            trace.clone(),
            Histograms::default(),
            readable_metrics(&file),
        );
        assert!(!worker.tracing_timer_running());

        // A session starts: the observer list tells the worker.
        trace.enabled.set(true);
        trace.observers().notify(|observer| observer.on_start());
        assert!(worker.tracing_timer_running());

        // A second start must not post a second tracing timer, so one counter
        // per second is emitted.
        trace.observers().notify(|observer| observer.on_start());
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(trace.counters.borrow().len(), 1);
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(trace.counters.borrow().len(), 2);
        let counter = trace.counters.borrow()[0].clone();
        assert_eq!(counter.category, TRACE_CATEGORY_FOR_PRESSURE_EVENTS);
        assert_eq!(counter.name, READABLE_HISTOGRAM_NAME);
        assert_eq!(counter.value, 0.12);
    }

    #[test]
    fn tracing_timer_stops_when_the_category_is_disabled() {
        let file = TempFile::new("timer-stop");
        let queue = TaskQueue::default();
        let trace = Rc::new(FakeTrace::default());
        trace.enabled.set(true);
        let worker = PressureMetricsWorker::start(
            &queue,
            trace.clone(),
            Histograms::default(),
            readable_metrics(&file),
        );
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(trace.counters.borrow().len(), 1);
        assert!(worker.tracing_timer_running());

        // The category is disabled. The next tick stops the timer and emits
        // nothing.
        trace.enabled.set(false);
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert!(!worker.tracing_timer_running());
        assert_eq!(trace.counters.borrow().len(), 1);
        queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(trace.counters.borrow().len(), 1);
    }

    #[test]
    fn uma_is_sampled_every_ten_minutes() {
        let file = TempFile::new("uma-interval");
        let queue = TaskQueue::default();
        let trace = Rc::new(FakeTrace::default());
        let histograms = Histograms::default();
        let _worker = PressureMetricsWorker::start(
            &queue,
            trace.clone(),
            histograms.clone(),
            readable_metrics(&file),
        );

        queue.fast_forward_by(TimeDelta::from_secs(9 * 60 + 59));
        assert_eq!(histograms.total(READABLE_HISTOGRAM_NAME), 0);
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(histograms.total(READABLE_HISTOGRAM_NAME), 1);
        queue.fast_forward_by(TimeDelta::from_secs(10 * 60));
        assert_eq!(histograms.total(READABLE_HISTOGRAM_NAME), 2);
        // The UMA value is the truncated `some avg10` of 0.12.
        assert_eq!(histograms.count(READABLE_HISTOGRAM_NAME, 0), 2);
    }

    #[test]
    fn dropping_the_worker_unregisters_it_from_the_observers() {
        let queue = TaskQueue::default();
        let trace = Rc::new(FakeTrace::default());
        let worker =
            PressureMetricsWorker::start(&queue, trace.clone(), Histograms::default(), Vec::new());
        assert!(!trace.observers().is_empty());
        drop(worker);
        assert!(trace.observers().is_empty());
        // The stopped timers have nothing left to run.
        queue.run_until_idle();
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn reporter_builds_the_worker_on_its_queue_and_destroys_it() {
        let queue = TaskQueue::default();
        let trace = Rc::new(FakeTrace::default());
        let reporter =
            PressureMetricsReporter::new(queue.clone(), trace.clone(), Histograms::default());
        // The worker is made when the queue runs its task.
        assert!(trace.observers().is_empty());
        queue.run_until_idle();
        assert!(!trace.observers().is_empty());

        // Dropping the bound posts the destruction of the worker to the queue.
        drop(reporter);
        queue.run_until_idle();
        assert!(trace.observers().is_empty());
    }

    #[test]
    fn reporter_posts_calls_to_the_worker_sequence() {
        let queue = TaskQueue::default();
        let trace = Rc::new(FakeTrace::default());
        let reporter =
            PressureMetricsReporter::new(queue.clone(), trace.clone(), Histograms::default());
        let seen = Rc::new(Cell::new(false));
        let flag = Rc::clone(&seen);
        reporter.post_to_worker(move |worker| {
            flag.set(worker.uma_timer_running());
        });
        assert!(!seen.get());
        queue.run_until_idle();
        assert!(seen.get());
    }
}
