// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/scheduler/net_task_queues_unittest.cc`.
//!
//! The C++ test runs a `SequenceManager` on the current thread. The sequence
//! manager here is [`FakeSequenceManager`]: it runs the queue with the lowest
//! priority value that has a task, as the C++ one does, and calls the observers
//! around each task. It does not have a message pump, so the run loop is
//! [`FakeSequenceManager::run_until_idle`].

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeTicks;

use super::*;
use crate::polling_proxy_config_service::now;
use crate::scheduler::net_task_priority::QueuePriority;

/// A queued task, with the time it was posted.
type QueuedTask = (Box<dyn FnOnce()>, TimeTicks);

/// The state of one queue of the fake sequence manager.
#[derive(Default)]
struct QueueState {
    tasks: RefCell<VecDeque<QueuedTask>>,
    priority: Cell<QueuePriority>,
    observers: RefCell<Vec<Rc<dyn TaskObserver>>>,
    on_task_completed: RefCell<Option<OnTaskCompletedHandler>>,
}

/// A sequence manager for the tests, which runs its queues by priority.
#[derive(Default)]
struct FakeSequenceManager {
    queues: RefCell<Vec<Rc<QueueState>>>,
}

impl FakeSequenceManager {
    /// Runs the tasks until no queue has one: the run loop of the C++ test.
    fn run_until_idle(&self) {
        loop {
            let next = self
                .queues
                .borrow()
                .iter()
                .filter(|queue| !queue.tasks.borrow().is_empty())
                .min_by_key(|queue| queue.priority.get())
                .cloned();
            let Some(queue) = next else {
                return;
            };
            let (task, queue_time) = queue
                .tasks
                .borrow_mut()
                .pop_front()
                .expect("the queue has a task");
            let pending_task = PendingTask { queue_time };
            let observers = queue.observers.borrow().clone();
            for observer in &observers {
                observer.will_process_task(&pending_task, false);
            }
            task();
            for observer in &observers {
                observer.did_process_task(&pending_task);
            }
            let handler = queue.on_task_completed.borrow().clone();
            if let Some(handler) = handler {
                handler(&pending_task);
            }
        }
    }
}

impl SequenceManager for FakeSequenceManager {
    fn create_task_queue(&self, _name: QueueName) -> Box<dyn TaskQueueHandle> {
        let state = Rc::new(QueueState::default());
        self.queues.borrow_mut().push(state.clone());
        Box::new(FakeQueueHandle { state })
    }
}

/// The handle of a queue of the fake sequence manager.
struct FakeQueueHandle {
    state: Rc<QueueState>,
}

impl TaskQueueHandle for FakeQueueHandle {
    fn set_queue_priority(&self, priority: QueuePriority) {
        self.state.priority.set(priority);
    }

    fn add_task_observer(&self, observer: Rc<dyn TaskObserver>) {
        self.state.observers.borrow_mut().push(observer);
    }

    fn task_runner(&self) -> Rc<dyn SingleThreadTaskRunner> {
        Rc::new(FakeTaskRunner {
            state: self.state.clone(),
        })
    }

    fn number_of_pending_tasks(&self) -> usize {
        self.state.tasks.borrow().len()
    }

    fn set_on_task_completed_handler(&self, handler: OnTaskCompletedHandler) {
        *self.state.on_task_completed.borrow_mut() = Some(handler);
    }
}

/// The runner of a queue of the fake sequence manager.
struct FakeTaskRunner {
    state: Rc<QueueState>,
}

impl SingleThreadTaskRunner for FakeTaskRunner {
    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.state.tasks.borrow_mut().push_back((task, now()));
    }
}

/// The histograms with every sample recorded, as
/// `MetricsSubSampler::ScopedAlwaysSampleForTesting` of the C++ test does.
struct AlwaysSampled(Histograms);

impl NetTaskMetrics for AlwaysSampled {
    fn should_record_subsampled(&self, _rate: f64) -> bool {
        true
    }

    fn uma_counts_1000(&self, name: &str, sample: usize) {
        self.0.uma_counts_1000(name, sample);
    }

    fn uma_times(&self, name: &str, sample: TimeDelta) {
        self.0.uma_times(name, sample);
    }

    fn now(&self) -> TimeTicks {
        self.0.now()
    }
}

/// The fixture of the C++ test: a sequence manager, the queues, and the
/// histograms that the queues record.
struct Fixture {
    sequence_manager: FakeSequenceManager,
    queues: NetTaskQueues,
    histograms: Histograms,
}

impl Fixture {
    fn new() -> Self {
        let sequence_manager = FakeSequenceManager::default();
        let histograms = Histograms::default();
        let metrics = AlwaysSampled(histograms.clone());
        let queues = NetTaskQueues::new(&sequence_manager, Rc::new(metrics));
        Self {
            sequence_manager,
            queues,
            histograms,
        }
    }
}

/// A task that records `name` in `calls`.
fn recording(calls: &Rc<RefCell<Vec<&'static str>>>, name: &'static str) -> Box<dyn FnOnce()> {
    let calls = calls.clone();
    Box::new(move || calls.borrow_mut().push(name))
}

// Tests that tasks posted to the default task runner are executed in order.
#[test]
fn simple_posting() {
    let fixture = Fixture::new();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let tq = fixture.queues.default_task_runner();

    tq.post_task(recording(&calls, "task_1"));
    tq.post_task(recording(&calls, "task_2"));
    let quit = Rc::new(Cell::new(false));
    let quit_flag = quit.clone();
    tq.post_task(Box::new(move || quit_flag.set(true)));

    fixture.sequence_manager.run_until_idle();
    assert_eq!(*calls.borrow(), ["task_1", "task_2"]);
    assert!(quit.get());
}

// Tests that tasks posted to different priority queues are executed according
// to their priority (highest priority first, then default).
#[test]
fn posting_to_multiple_queues() {
    let fixture = Fixture::new();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let tq1 = fixture.queues.default_task_runner();
    let tq2 = fixture.queues.task_runner(RequestPriority::Highest);

    tq2.post_task(recording(&calls, "task_2"));
    tq1.post_task(recording(&calls, "task_1"));
    let quit = Rc::new(Cell::new(false));
    let quit_flag = quit.clone();
    tq1.post_task(Box::new(move || quit_flag.set(true)));

    fixture.sequence_manager.run_until_idle();
    assert_eq!(*calls.borrow(), ["task_2", "task_1"]);
    assert!(quit.get());

    // Each task records the number of pending tasks of all queues, when it is
    // about to run: 2, then 1, then 0.
    let mut total = fixture
        .histograms
        .samples("NetworkService.Scheduler.IOThread.NumberOfPendingTasks.Total");
    total.sort_unstable();
    assert_eq!(total, [0, 1, 2]);
}

// Each queue records its own pending count and queuing time, under the name of
// its priority.
#[test]
fn histograms_are_named_by_priority() {
    let fixture = Fixture::new();
    let tq = fixture.queues.task_runner(RequestPriority::Highest);
    tq.post_task(Box::new(|| {}));

    fixture.sequence_manager.run_until_idle();
    assert_eq!(
        fixture
            .histograms
            .samples("NetworkService.Scheduler.IOThread.NumberOfPendingTasks.HighestQueue"),
        [0]
    );
    assert_eq!(
        fixture
            .histograms
            .total("NetworkService.Scheduler.IOThread.QueuingTime.HighestQueue"),
        1
    );
    assert_eq!(
        fixture
            .histograms
            .total("NetworkService.Scheduler.IOThread.NumberOfPendingTasks.LowestQueue"),
        0
    );
}

// The queues are created with the priorities that the C++ gives them: the
// highest `RequestPriority` has the lowest queue priority value.
#[test]
fn queue_priorities_are_inverted() {
    let fixture = Fixture::new();
    let queues = fixture.sequence_manager.queues.borrow();
    let priorities: Vec<QueuePriority> = queues.iter().map(|queue| queue.priority.get()).collect();
    assert_eq!(priorities, [5, 4, 3, 2, 1, 0]);
}

// `GetTaskQueueName` and `PriorityToString` cover every priority.
#[test]
fn queue_names_and_strings() {
    assert_eq!(
        get_task_queue_name(RequestPriority::Throttled),
        QueueName::NetworkServiceThreadThrottledTq
    );
    assert_eq!(
        get_task_queue_name(RequestPriority::Highest),
        QueueName::NetworkServiceThreadHighestTq
    );
    assert_eq!(priority_to_string(RequestPriority::Idle), "Idle");
    assert_eq!(priority_to_string(RequestPriority::Medium), "Medium");
}

// The real subsampling draws for each sample: a rate of 0 never records, and a
// rate of 1 always records.
#[test]
fn histograms_subsample_at_the_given_rate() {
    let histograms = Histograms::default();
    assert!((0..1000).all(|_| !histograms.should_record_subsampled(0.0)));
    assert!((0..1000).all(|_| histograms.should_record_subsampled(1.0)));
}
