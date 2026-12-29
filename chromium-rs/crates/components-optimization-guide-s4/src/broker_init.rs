// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/broker_init.h`
//! and `.cc`.
//!
//! `BrokerInit` holds the tasks that wait for the capabilities of the model
//! broker. The C++ `WeakPtr` of the posted flush is a `Weak` of the state, so a
//! flush that runs after the `BrokerInit` is dropped does nothing.
//!
//! Differences from the C++:
//! - The sequence checker is not here, since each `BrokerInit` is used from the
//!   thread that made it.
//! - The task runner is the [`TaskQueue`] of `chromium-base`, which is passed in.
//! - The elapsed time comes from a [`Clock`], and the histogram is written to a
//!   [`Histograms`] that is passed in. The C++ `UmaHistogramLongTimes100` records
//!   milliseconds, which is what the samples are here.

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeTicks};
use services_webnn_s1::on_device_model_capabilities::Capabilities;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

/// The name of the histogram of the consumer wait latency.
const CONSUMER_WAIT_LATENCY_HISTOGRAM: &str =
    "OptimizationGuide.OnDeviceModel.ModelBrokerConsumerWaitLatency";

/// `BrokerInit::TaskCallback`: a task that runs with the capabilities.
pub type TaskCallback = Box<dyn FnOnce(&Capabilities)>;

#[derive(Default)]
struct State {
    capabilities: Option<Capabilities>,
    tasks: VecDeque<TaskCallback>,
    flush_scheduled: bool,
    /// The start of the consumer wait timer, once a consumer task is queued.
    consumer_wait_start: Option<TimeTicks>,
}

/// `optimization_guide::BrokerInit`.
pub struct BrokerInit {
    state: Rc<RefCell<State>>,
    task_runner: TaskQueue,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
}

impl BrokerInit {
    /// The constructor. `task_runner` is the sequence that `Complete` posts the
    /// flush to.
    pub fn new(task_runner: TaskQueue, clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        Self {
            state: Rc::new(RefCell::new(State::default())),
            task_runner,
            clock,
            histograms,
        }
    }

    /// `is_complete`.
    pub fn is_complete(&self) -> bool {
        self.state.borrow().capabilities.is_some()
    }

    /// `QueueTask`. Runs the task now when the capabilities are known and no
    /// flush is pending. Otherwise the task waits in the queue.
    pub fn queue_task(&self, task: TaskCallback) {
        let ready = {
            let state = self.state.borrow();
            match &state.capabilities {
                Some(capabilities) if !state.flush_scheduled => Some(capabilities.clone()),
                _ => None,
            }
        };
        if let Some(capabilities) = ready {
            task(&capabilities);
            return;
        }
        self.state.borrow_mut().tasks.push_back(task);
    }

    /// `QueueConsumerTask`. The first consumer task starts the wait timer, and
    /// records a zero latency when the capabilities are already known.
    pub fn queue_consumer_task(&self, task: TaskCallback) {
        let timer_running = self.state.borrow().consumer_wait_start.is_some();
        if !timer_running {
            let start = self.clock.now_ticks();
            self.state.borrow_mut().consumer_wait_start = Some(start);
            if self.is_complete() {
                self.histograms.record(CONSUMER_WAIT_LATENCY_HISTOGRAM, 0);
            }
        }
        self.queue_task(task);
    }

    /// `Complete`. Later calls do nothing. Queued tasks run in a posted flush,
    /// not now, so that they do not re-enter this object.
    pub fn complete(&self, capabilities: Capabilities) {
        if self.is_complete() {
            return;
        }
        let wait_start = self.state.borrow().consumer_wait_start;
        if let Some(start) = wait_start {
            let elapsed = self.clock.now_ticks() - start;
            self.histograms
                .record(CONSUMER_WAIT_LATENCY_HISTOGRAM, elapsed.in_millis());
        }
        let post_flush = {
            let mut state = self.state.borrow_mut();
            state.capabilities = Some(capabilities);
            if state.tasks.is_empty() {
                false
            } else {
                state.flush_scheduled = true;
                true
            }
        };
        if post_flush {
            let weak = Rc::downgrade(&self.state);
            self.task_runner.post(move || flush_tasks(&weak));
        }
    }
}

/// `BrokerInit::FlushTasks`. Runs the queued tasks in order. The object is
/// looked up again before each task, since a task may drop it.
fn flush_tasks(weak: &Weak<RefCell<State>>) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let capabilities = state.borrow().capabilities.clone();
    drop(state);
    let Some(capabilities) = capabilities else {
        return;
    };
    loop {
        let Some(state) = weak.upgrade() else {
            return;
        };
        // The task is taken out before it runs, and the borrow ends before that.
        let task = state.borrow_mut().tasks.pop_front();
        let Some(task) = task else {
            break;
        };
        drop(state);
        task(&capabilities);
    }
    if let Some(state) = weak.upgrade() {
        let mut state = state.borrow_mut();
        state.flush_scheduled = false;
        state.tasks.shrink_to_fit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TestClock, TimeDelta};
    use services_webnn_s1::on_device_model_capabilities::CapabilityFlags;

    /// A `TestFuture` of the capabilities: the callback stores the value.
    #[derive(Clone, Default)]
    struct Future {
        value: Rc<RefCell<Option<Capabilities>>>,
    }

    impl Future {
        fn callback(&self) -> TaskCallback {
            let value = Rc::clone(&self.value);
            Box::new(move |capabilities: &Capabilities| {
                *value.borrow_mut() = Some(capabilities.clone());
            })
        }

        fn is_ready(&self) -> bool {
            self.value.borrow().is_some()
        }

        fn get(&self) -> Option<Capabilities> {
            self.value.borrow().clone()
        }
    }

    /// The task runner and the clock, moved together as the mock time does.
    struct Env {
        queue: TaskQueue,
        clock: Rc<TestClock>,
        histograms: Histograms,
    }

    impl Env {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                clock: Rc::new(TestClock::default()),
                histograms: Histograms::default(),
            }
        }

        fn init(&self) -> BrokerInit {
            BrokerInit::new(
                self.queue.clone(),
                Rc::clone(&self.clock) as Rc<dyn Clock>,
                self.histograms.clone(),
            )
        }

        fn fast_forward(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
            self.clock.advance(delta);
        }
    }

    const CONSUMER_WAIT_LATENCY: &str =
        "OptimizationGuide.OnDeviceModel.ModelBrokerConsumerWaitLatency";

    fn caps(flags: &[CapabilityFlags]) -> Capabilities {
        flags.iter().copied().collect()
    }

    #[test]
    fn queues_tasks_until_complete_and_ignores_subsequent_complete() {
        let env = Env::new();
        let init = env.init();
        assert!(!init.is_complete());
        let first = Future::default();
        let second = Future::default();
        init.queue_task(first.callback());
        init.queue_task(second.callback());
        assert!(!init.is_complete());
        assert!(!first.is_ready());
        assert!(!second.is_ready());

        let initial = caps(&[CapabilityFlags::ImageInput]);
        init.complete(initial.clone());
        assert!(init.is_complete());
        // Queued tasks run asynchronously to avoid re-entrancy into complete().
        assert!(!first.is_ready());
        assert!(!second.is_ready());
        env.queue.run_until_idle();
        assert_eq!(first.get(), Some(initial.clone()));
        assert_eq!(second.get(), Some(initial.clone()));

        // Subsequent complete() calls are a no-op.
        init.complete(caps(&[CapabilityFlags::AudioInput]));
        let post_init = Future::default();
        init.queue_task(post_init.callback());
        assert!(post_init.is_ready());
        assert_eq!(post_init.get(), Some(initial));
    }

    #[test]
    fn records_consumer_wait_latency_once_for_pre_init_consumer_task() {
        let env = Env::new();
        let init = Rc::new(env.init());
        // Non-consumer tasks must not start consumer wait telemetry.
        let non_consumer = Future::default();
        init.queue_task(non_consumer.callback());
        // First consumer task at t=5s; subsequent consumer task at t=9s must not
        // overwrite the wait timer.
        env.fast_forward(TimeDelta::from_secs(5));
        let first_consumer = Future::default();
        let reentrant_task = Future::default();
        let first_callback = first_consumer.callback();
        let reentrant_callback = reentrant_task.callback();
        let reentrant_init = Rc::clone(&init);
        init.queue_consumer_task(Box::new(move |capabilities: &Capabilities| {
            first_callback(capabilities);
            reentrant_init.queue_consumer_task(reentrant_callback);
        }));
        env.fast_forward(TimeDelta::from_secs(4));
        let second_consumer = Future::default();
        init.queue_consumer_task(second_consumer.callback());
        assert_eq!(env.histograms.total(CONSUMER_WAIT_LATENCY), 0);
        env.fast_forward(TimeDelta::from_secs(11));

        let initial = caps(&[CapabilityFlags::ImageInput]);
        init.complete(initial.clone());
        env.queue.run_until_idle();
        assert_eq!(non_consumer.get(), Some(initial.clone()));
        assert_eq!(first_consumer.get(), Some(initial.clone()));
        assert_eq!(reentrant_task.get(), Some(initial.clone()));
        assert_eq!(second_consumer.get(), Some(initial.clone()));
        assert_eq!(env.histograms.samples(CONSUMER_WAIT_LATENCY), vec![15_000]);

        // Subsequent complete() and post-init consumer tasks must not emit again.
        env.fast_forward(TimeDelta::from_secs(5));
        init.complete(initial.clone());
        let post_init = Future::default();
        init.queue_consumer_task(post_init.callback());
        env.queue.run_until_idle();
        assert_eq!(post_init.get(), Some(initial));
        assert_eq!(env.histograms.total(CONSUMER_WAIT_LATENCY), 1);
    }

    #[test]
    fn records_zero_consumer_wait_latency_for_post_init_consumer_task() {
        let env = Env::new();
        let init = env.init();
        let non_consumer = Future::default();
        init.queue_task(non_consumer.callback());
        env.fast_forward(TimeDelta::from_secs(12));
        init.complete(Capabilities::new());
        assert!(!non_consumer.is_ready());
        env.queue.run_until_idle();
        assert!(non_consumer.is_ready());
        assert_eq!(env.histograms.total(CONSUMER_WAIT_LATENCY), 0);

        env.fast_forward(TimeDelta::from_secs(5));
        let first_consumer = Future::default();
        init.queue_consumer_task(first_consumer.callback());
        assert!(first_consumer.is_ready());
        assert_eq!(env.histograms.samples(CONSUMER_WAIT_LATENCY), vec![0]);
        assert_eq!(env.histograms.total(CONSUMER_WAIT_LATENCY), 1);
        let second_consumer = Future::default();
        init.queue_consumer_task(second_consumer.callback());
        assert!(second_consumer.is_ready());
        assert_eq!(env.histograms.total(CONSUMER_WAIT_LATENCY), 1);
    }

    #[test]
    fn records_zero_consumer_wait_latency_for_reentrant_consumer_from_non_consumer_task() {
        let env = Env::new();
        let init = Rc::new(env.init());
        let reentrant_task = Future::default();
        let callback = reentrant_task.callback();
        let reentrant_init = Rc::clone(&init);
        init.queue_task(Box::new(move |_capabilities: &Capabilities| {
            reentrant_init.queue_consumer_task(callback);
        }));
        env.fast_forward(TimeDelta::from_secs(10));
        let initial = caps(&[CapabilityFlags::AudioInput]);
        init.complete(initial.clone());
        env.queue.run_until_idle();
        assert_eq!(reentrant_task.get(), Some(initial));
        assert_eq!(env.histograms.samples(CONSUMER_WAIT_LATENCY), vec![0]);
    }

    #[test]
    fn does_not_record_consumer_wait_latency_if_destroyed_before_init() {
        let env = Env::new();
        let init = env.init();
        let consumer_task = Future::default();
        init.queue_consumer_task(consumer_task.callback());
        env.fast_forward(TimeDelta::from_secs(10));
        drop(init);
        assert!(!consumer_task.is_ready());
        assert_eq!(env.histograms.total(CONSUMER_WAIT_LATENCY), 0);
    }

    #[test]
    fn preserves_fifo_order_across_pending_flush_and_reentrant_tasks() {
        let env = Env::new();
        let init = Rc::new(env.init());
        let order: Rc<RefCell<Vec<i32>>> = Rc::new(RefCell::new(Vec::new()));
        let push = |value: i32| {
            let order = Rc::clone(&order);
            Box::new(move |_capabilities: &Capabilities| order.borrow_mut().push(value))
                as TaskCallback
        };
        let reentrant_init = Rc::clone(&init);
        let reentrant_push = push(4);
        let order_first = Rc::clone(&order);
        init.queue_task(Box::new(move |_capabilities: &Capabilities| {
            order_first.borrow_mut().push(1);
            reentrant_init.queue_task(reentrant_push);
        }));
        init.queue_task(push(2));
        init.complete(Capabilities::new());
        init.queue_task(push(3));
        assert!(order.borrow().is_empty());
        env.queue.run_until_idle();
        assert_eq!(*order.borrow(), vec![1, 2, 3, 4]);
        init.queue_task(push(5));
        assert_eq!(*order.borrow(), vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn destruction_before_flush_cancels_pending_tasks() {
        let env = Env::new();
        let init = env.init();
        let ran = Rc::new(RefCell::new(false));
        let ran_task = Rc::clone(&ran);
        init.queue_task(Box::new(move |_capabilities: &Capabilities| {
            *ran_task.borrow_mut() = true;
        }));
        init.complete(Capabilities::new());
        drop(init);
        env.queue.run_until_idle();
        assert!(!*ran.borrow());
    }

    #[test]
    fn destruction_during_flush_stops_safely() {
        let env = Env::new();
        let holder: Rc<RefCell<Option<BrokerInit>>> = Rc::new(RefCell::new(Some(env.init())));
        let order: Rc<RefCell<Vec<i32>>> = Rc::new(RefCell::new(Vec::new()));
        {
            let guard = holder.borrow();
            let init = guard.as_ref().expect("init");
            let holder_task = Rc::clone(&holder);
            let order_first = Rc::clone(&order);
            init.queue_task(Box::new(move |_capabilities: &Capabilities| {
                order_first.borrow_mut().push(1);
                let taken = holder_task.borrow_mut().take();
                drop(taken);
            }));
            let order_second = Rc::clone(&order);
            init.queue_task(Box::new(move |_capabilities: &Capabilities| {
                order_second.borrow_mut().push(2);
            }));
            init.complete(Capabilities::new());
        }
        env.queue.run_until_idle();
        assert_eq!(*order.borrow(), vec![1]);
    }
}
