// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/scheduler/net_task_queues.{h,cc}`: the task queues of the
//! network thread, one per `RequestPriority`, and the observer that records
//! their state when a task runs.
//!
//! The C++ uses `base::sequence_manager`, which no crate has. The part that
//! this class calls is the traits of this module: [`SequenceManager`],
//! [`TaskQueueHandle`], [`TaskObserver`], [`SingleThreadTaskRunner`] and
//! [`NetTaskMetrics`]. The tests use a sequence manager of their own, which
//! runs the queues by priority.
//!
//! The trace counters of `OnWillProcessTask` are not ported, because tracing is
//! left out. The histograms and the subsampling are. The queue names for
//! tracing are [`QueueName`], with the numbers of `chrome_track_event.proto`.

use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::token::{Random, SystemRandom};
use net_base_s2::request_priority::{RequestPriority, DEFAULT_PRIORITY};

use super::net_task_priority::{QueuePriority, PRIORITY_COUNT};
use crate::polling_proxy_config_service::now;

/// `NUM_PRIORITIES`: the number of network queues.
const NUM_PRIORITIES: usize = net_base_s2::request_priority::NUM_PRIORITIES;

/// The priorities by index, which is the value of `net::RequestPriority` in
/// the C++ loops (`static_cast<RequestPriority>(i)`).
const ALL_PRIORITIES: [RequestPriority; NUM_PRIORITIES] = [
    RequestPriority::Throttled,
    RequestPriority::Idle,
    RequestPriority::Lowest,
    RequestPriority::Low,
    RequestPriority::Medium,
    RequestPriority::Highest,
];

/// `SequenceManagerTask::QueueName` of `chrome_track_event.proto`, for the
/// network queues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueName {
    /// `NETWORK_SERVICE_THREAD_THROTTLED_TQ = 62`.
    NetworkServiceThreadThrottledTq,
    /// `NETWORK_SERVICE_THREAD_IDLE_TQ = 63`.
    NetworkServiceThreadIdleTq,
    /// `NETWORK_SERVICE_THREAD_LOWEST_TQ = 64`.
    NetworkServiceThreadLowestTq,
    /// `NETWORK_SERVICE_THREAD_LOW_TQ = 65`.
    NetworkServiceThreadLowTq,
    /// `NETWORK_SERVICE_THREAD_MEDIUM_TQ = 66`.
    NetworkServiceThreadMediumTq,
    /// `NETWORK_SERVICE_THREAD_HIGHEST_TQ = 67`.
    NetworkServiceThreadHighestTq,
}

/// `GetTaskQueueName`: the name of the queue for a priority.
pub fn get_task_queue_name(priority: RequestPriority) -> QueueName {
    match priority {
        RequestPriority::Throttled => QueueName::NetworkServiceThreadThrottledTq,
        RequestPriority::Idle => QueueName::NetworkServiceThreadIdleTq,
        RequestPriority::Lowest => QueueName::NetworkServiceThreadLowestTq,
        RequestPriority::Low => QueueName::NetworkServiceThreadLowTq,
        RequestPriority::Medium => QueueName::NetworkServiceThreadMediumTq,
        RequestPriority::Highest => QueueName::NetworkServiceThreadHighestTq,
    }
}

/// `PriorityToString`: the name of a priority in the histograms.
pub fn priority_to_string(priority: RequestPriority) -> &'static str {
    match priority {
        RequestPriority::Throttled => "Throttled",
        RequestPriority::Idle => "Idle",
        RequestPriority::Lowest => "Lowest",
        RequestPriority::Low => "Low",
        RequestPriority::Medium => "Medium",
        RequestPriority::Highest => "Highest",
    }
}

/// `base::PendingTask`: the fields of a task that the observers read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingTask {
    /// When the task was posted to its queue.
    pub queue_time: TimeTicks,
}

/// `base::TaskObserver`.
pub trait TaskObserver {
    /// Called before a task of the queue runs.
    fn will_process_task(&self, pending_task: &PendingTask, was_blocked_or_low_priority: bool);
    /// Called after a task of the queue ran.
    fn did_process_task(&self, pending_task: &PendingTask);
}

/// `base::SingleThreadTaskRunner`: posts closures to one thread.
/// `chromium_base::task::TaskQueue` is not a runner, so this trait is the part
/// of the runner that the queues give out.
pub trait SingleThreadTaskRunner {
    /// Posts `task` to run on the thread, in order with the other tasks of the
    /// queue.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// `base::sequence_manager::TaskQueue::OnTaskCompletedHandler`.
pub type OnTaskCompletedHandler = Rc<dyn Fn(&PendingTask)>;

/// The calls that [`NetTaskQueues`] makes on a `TaskQueue::Handle`.
pub trait TaskQueueHandle {
    /// `SetQueuePriority`. A lower value runs first.
    fn set_queue_priority(&self, priority: QueuePriority);
    /// `AddTaskObserver`.
    fn add_task_observer(&self, observer: Rc<dyn TaskObserver>);
    /// `task_runner()`.
    fn task_runner(&self) -> Rc<dyn SingleThreadTaskRunner>;
    /// `GetNumberOfPendingTasks()`.
    fn number_of_pending_tasks(&self) -> usize;
    /// `SetOnTaskCompletedHandler`.
    fn set_on_task_completed_handler(&self, handler: OnTaskCompletedHandler);
}

/// The calls that [`NetTaskQueues`] makes on a `SequenceManager`.
pub trait SequenceManager {
    /// `CreateTaskQueue(TaskQueue::Spec(name))`.
    fn create_task_queue(&self, name: QueueName) -> Box<dyn TaskQueueHandle>;
}

/// The histograms, the sampling and the clock of the queues.
pub trait NetTaskMetrics {
    /// `base::ShouldRecordSubsampledMetric(rate)`.
    fn should_record_subsampled(&self, rate: f64) -> bool;
    /// `base::UmaHistogramCounts1000(name, sample)`.
    fn uma_counts_1000(&self, name: &str, sample: usize);
    /// `base::UmaHistogramTimes(name, sample)`: recorded in milliseconds.
    fn uma_times(&self, name: &str, sample: TimeDelta);
    /// `base::TimeTicks::Now()`.
    fn now(&self) -> TimeTicks;
}

/// `chromium_base::metrics::Histograms` as the metrics of the queues. The
/// subsampling draws a random number for each task, as
/// `base::ShouldRecordSubsampledMetric` does.
impl NetTaskMetrics for Histograms {
    fn should_record_subsampled(&self, rate: f64) -> bool {
        SystemRandom.double() < rate
    }

    fn uma_counts_1000(&self, name: &str, sample: usize) {
        self.record(name, i64::try_from(sample).unwrap_or(i64::MAX));
    }

    fn uma_times(&self, name: &str, sample: TimeDelta) {
        self.record(name, sample.in_millis());
    }

    fn now(&self) -> TimeTicks {
        now()
    }
}

/// `NetworkTaskObserver`: observes the task execution of one queue, and passes
/// it to [`NetTaskQueues`]. It holds a `Weak`, since the queues own it. The C++
/// `PassKey<NetworkTaskObserver>` is the private type of this observer, so
/// `OnWillProcessTask` is not public here.
struct NetworkTaskObserver {
    priority: RequestPriority,
    net_task_queues: Weak<Inner>,
}

impl TaskObserver for NetworkTaskObserver {
    fn will_process_task(&self, pending_task: &PendingTask, _was_blocked_or_low_priority: bool) {
        if let Some(inner) = self.net_task_queues.upgrade() {
            inner.on_will_process_task(self.priority, pending_task);
        }
    }

    fn did_process_task(&self, _pending_task: &PendingTask) {}
}

/// The state of [`NetTaskQueues`], which the observers reach with a `Weak`.
struct Inner {
    /// The queues, by `RequestPriority` index.
    task_queues: Vec<Box<dyn TaskQueueHandle>>,
    /// The runners, one for each queue.
    task_runners: Vec<Rc<dyn SingleThreadTaskRunner>>,
    metrics: Rc<dyn NetTaskMetrics>,
}

impl Inner {
    /// `NetTaskQueues::OnWillProcessTask`, without the trace counters.
    fn on_will_process_task(&self, priority: RequestPriority, pending_task: &PendingTask) {
        // Sample the histograms, to reduce the cost of recording.
        if !self.metrics.should_record_subsampled(0.001) {
            return;
        }
        let mut total_pending_tasks = 0;
        let mut pending_tasks = 0;
        for (index, queue) in self.task_queues.iter().enumerate() {
            let count = queue.number_of_pending_tasks();
            total_pending_tasks += count;
            if ALL_PRIORITIES[index] == priority {
                pending_tasks = count;
            }
        }
        self.metrics.uma_counts_1000(
            "NetworkService.Scheduler.IOThread.NumberOfPendingTasks.Total",
            total_pending_tasks,
        );
        let queue_name = priority_to_string(priority);
        self.metrics.uma_counts_1000(
            &format!("NetworkService.Scheduler.IOThread.NumberOfPendingTasks.{queue_name}Queue"),
            pending_tasks,
        );
        let queuing_time = self.metrics.now() - pending_task.queue_time;
        self.metrics.uma_times(
            &format!("NetworkService.Scheduler.IOThread.QueuingTime.{queue_name}Queue"),
            queuing_time,
        );
    }
}

/// `net::NetTaskQueues`: the task queues of the network thread, with one
/// `RequestPriority` each.
pub struct NetTaskQueues {
    inner: Rc<Inner>,
}

impl NetTaskQueues {
    /// `NetTaskQueues(sequence_manager)`: creates the queues, their observers
    /// and their runners.
    pub fn new(sequence_manager: &dyn SequenceManager, metrics: Rc<dyn NetTaskMetrics>) -> Self {
        let inner = Rc::new_cyclic(|weak: &Weak<Inner>| {
            let mut task_queues = Vec::with_capacity(NUM_PRIORITIES);
            for (index, priority) in ALL_PRIORITIES.into_iter().enumerate() {
                let queue = sequence_manager.create_task_queue(get_task_queue_name(priority));
                // The priorities of the sequence manager are in descending
                // order, and those of `RequestPriority` in ascending order, so
                // the value is inverted.
                let queue_priority = (PRIORITY_COUNT as usize - 1 - index) as QueuePriority;
                queue.set_queue_priority(queue_priority);

                let observer = Rc::new(NetworkTaskObserver {
                    priority,
                    net_task_queues: weak.clone(),
                });
                // The queue keeps the observer alive, as the sequence manager
                // of the C++ does with the pointer that it is given.
                queue.add_task_observer(observer);
                task_queues.push(queue);
            }
            let task_runners = task_queues
                .iter()
                .map(|queue| queue.task_runner())
                .collect();
            Inner {
                task_queues,
                task_runners,
                metrics,
            }
        });
        Self { inner }
    }

    /// `GetDefaultTaskRunner()`: the runner for `DEFAULT_PRIORITY`.
    pub fn default_task_runner(&self) -> Rc<dyn SingleThreadTaskRunner> {
        self.task_runner(DEFAULT_PRIORITY)
    }

    /// `GetDefaultTaskQueue()`: the queue for `DEFAULT_PRIORITY`.
    pub fn default_task_queue(&self) -> &dyn TaskQueueHandle {
        self.task_queue(DEFAULT_PRIORITY)
    }

    /// `GetTaskRunner(priority)`.
    pub fn task_runner(&self, priority: RequestPriority) -> Rc<dyn SingleThreadTaskRunner> {
        self.inner.task_runners[priority as usize].clone()
    }

    /// `GetTaskQueue(priority)`.
    fn task_queue(&self, priority: RequestPriority) -> &dyn TaskQueueHandle {
        self.inner.task_queues[priority as usize].as_ref()
    }

    /// `SetOnTaskCompletedHandler(handler)`: sets the handler on every queue.
    pub fn set_on_task_completed_handler(&self, handler: OnTaskCompletedHandler) {
        for queue in &self.inner.task_queues {
            queue.set_on_task_completed_handler(handler.clone());
        }
    }
}

#[cfg(test)]
mod tests;
