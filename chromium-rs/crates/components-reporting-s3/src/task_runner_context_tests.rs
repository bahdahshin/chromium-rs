// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/util/task_runner_context_unittest.cc`.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use chromium_base::time::TimeDelta;
use components_reporting_s1::status::{error, Status};
use components_skills_s1::statusor::StatusOr;

use crate::sequenced_runner::{post_to_thread_pool, SequencedTaskRunner};
use crate::task_runner_context::{
    start, ResponseCallback, TaskRunnerContext, TaskRunnerContextImpl,
};
use crate::test_support_callbacks::{TestCallbackWaiter, TestEvent};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn new_runner() -> Arc<SequencedTaskRunner> {
    Arc::new(SequencedTaskRunner::new())
}

// This is the simplest test - runs one action only on a sequenced task runner.
struct SingleActionContext {
    base: TaskRunnerContext<Self, bool>,
}

impl TaskRunnerContextImpl for SingleActionContext {
    type Response = bool;

    fn state(&self) -> &TaskRunnerContext<Self, bool> {
        &self.base
    }

    fn state_mut(&mut self) -> &mut TaskRunnerContext<Self, bool> {
        &mut self.base
    }

    fn on_start(&mut self) {
        self.response(true);
    }
}

#[test]
fn single_action() {
    let test_event = TestEvent::new();
    let runner = new_runner();
    start(SingleActionContext {
        base: TaskRunnerContext::new(test_event.cb(), Arc::clone(&runner)),
    });
    assert!(test_event.result());
}

// This test runs a series of action on a sequenced task runner.
struct SeriesOfActionsContext {
    base: TaskRunnerContext<Self, u32>,
    init_value: u32,
}

impl SeriesOfActionsContext {
    fn halve(&mut self, value: u32, log: u32) {
        if value <= 1 {
            self.response(log);
            return;
        }
        self.schedule(move |context: &mut Self| context.halve(value / 2, log + 1));
    }
}

impl TaskRunnerContextImpl for SeriesOfActionsContext {
    type Response = u32;

    fn state(&self) -> &TaskRunnerContext<Self, u32> {
        &self.base
    }

    fn state_mut(&mut self) -> &mut TaskRunnerContext<Self, u32> {
        &mut self.base
    }

    fn on_start(&mut self) {
        let init_value = self.init_value;
        self.halve(init_value, 0);
    }
}

#[test]
fn series_of_actions() {
    let test_event = TestEvent::new();
    start(SeriesOfActionsContext {
        base: TaskRunnerContext::new(test_event.cb(), new_runner()),
        init_value: 128,
    });
    assert_eq!(test_event.result(), 7);
}

// This test runs the same series of actions injecting delays.
struct SeriesOfDelaysContext {
    base: TaskRunnerContext<Self, u32>,
    init_value: u32,
    delay: TimeDelta,
}

impl SeriesOfDelaysContext {
    fn halve(&mut self, value: u32, log: u32) {
        if value <= 1 {
            self.response(log);
            return;
        }
        self.delay += TimeDelta::from_secs_f64(0.1);
        let delay = self.delay;
        self.schedule_after(delay, move |context: &mut Self| {
            context.halve(value / 2, log + 1)
        });
    }
}

impl TaskRunnerContextImpl for SeriesOfDelaysContext {
    type Response = u32;

    fn state(&self) -> &TaskRunnerContext<Self, u32> {
        &self.base
    }

    fn state_mut(&mut self) -> &mut TaskRunnerContext<Self, u32> {
        &mut self.base
    }

    fn on_start(&mut self) {
        let init_value = self.init_value;
        self.halve(init_value, 0);
    }
}

#[test]
fn series_of_delays() {
    let test_event = TestEvent::new();
    start(SeriesOfDelaysContext {
        base: TaskRunnerContext::new(test_event.cb(), new_runner()),
        init_value: 128,
        delay: TimeDelta::from_secs_f64(0.1),
    });
    assert_eq!(test_event.result(), 7);
}

// This test runs the same series of actions offsetting them to a random threads
// and then taking control back to the sequenced task runner.
struct SeriesOfAsyncsContext {
    base: TaskRunnerContext<Self, u32>,
    init_value: u32,
    delay: TimeDelta,
}

impl SeriesOfAsyncsContext {
    fn halve(&mut self, value: u32, log: u32) {
        if value <= 1 {
            self.response(log);
            return;
        }
        // Perform a calculation on a generic thread pool with delay,
        // then get back to the sequence by posting to it from there.
        self.delay += TimeDelta::from_secs_f64(0.1);
        let delay = self.delay;
        let runner = Arc::clone(self.state().task_runner());
        let Some(me) = self.state().self_handle() else {
            return;
        };
        post_to_thread_pool(move || {
            thread::sleep(Duration::from_micros(delay.in_micros() as u64));
            // Action executed asynchronously.
            let value = value / 2;
            let log = log + 1;
            // Getting back to the sequence.
            runner.post_task(move || {
                let mut context = lock(&me);
                context.halve(value, log);
            });
        });
    }
}

impl TaskRunnerContextImpl for SeriesOfAsyncsContext {
    type Response = u32;

    fn state(&self) -> &TaskRunnerContext<Self, u32> {
        &self.base
    }

    fn state_mut(&mut self) -> &mut TaskRunnerContext<Self, u32> {
        &mut self.base
    }

    fn on_start(&mut self) {
        let init_value = self.init_value;
        self.halve(init_value, 0);
    }
}

#[test]
fn series_of_asyncs() {
    let test_event = TestEvent::new();
    start(SeriesOfAsyncsContext {
        base: TaskRunnerContext::new(test_event.cb(), new_runner()),
        init_value: 128,
        delay: TimeDelta::from_secs_f64(0.1),
    });
    assert_eq!(test_event.result(), 7);
}

// This test calculates Fibonacci as a tree of recurrent actions on a sequenced
// task runner. Note that 2 actions are scheduled in parallel.

// Helper class accepts multiple 'AddIncoming' calls to add numbers,
// and invokes 'callback' when last reference to it is dropped.
struct Summator {
    result: AtomicU32,
    callback: Mutex<Option<ResponseCallback<u32>>>,
}

impl Summator {
    fn new(callback: ResponseCallback<u32>) -> Arc<Self> {
        Arc::new(Self {
            result: AtomicU32::new(0),
            callback: Mutex::new(Some(callback)),
        })
    }

    fn add_incoming(&self, incoming: u32) {
        self.result.fetch_add(incoming, Ordering::SeqCst);
    }
}

impl Drop for Summator {
    fn drop(&mut self) {
        let callback = lock(&self.callback).take();
        let Some(callback) = callback else {
            panic!("Summator callback already run");
        };
        callback(self.result.load(Ordering::SeqCst));
    }
}

// Context class for Fibonacci asynchronous recursion tree.
struct TreeOfActionsContext {
    base: TaskRunnerContext<Self, u32>,
    init_value: u32,
}

impl TreeOfActionsContext {
    fn fibonacci_split(&mut self, value: u32, join: Arc<Summator>) {
        if value < 2 {
            join.add_incoming(value); // Fib(0) == 1, Fib(1) == 1
            return; // No more actions to schedule.
        }
        // Schedule two asynchronous recursive calls.
        // 'join' above will self-destruct once both callbacks complete
        // and drop references to it. Each callback spawns additional
        // callbacks, and when they complete, adds the results to its
        // own 'Summator' instance.
        for subval in [value - 1, value - 2] {
            let parent = Arc::clone(&join);
            let child = Summator::new(Box::new(move |incoming: u32| {
                parent.add_incoming(incoming);
            }));
            self.schedule(move |context: &mut Self| context.fibonacci_split(subval, child));
        }
    }
}

impl TaskRunnerContextImpl for TreeOfActionsContext {
    type Response = u32;

    fn state(&self) -> &TaskRunnerContext<Self, u32> {
        &self.base
    }

    fn state_mut(&mut self) -> &mut TaskRunnerContext<Self, u32> {
        &mut self.base
    }

    fn on_start(&mut self) {
        // The response is sent on the sequence, after the summator that
        // produces it has been dropped. The summator may be dropped while this
        // context is locked, so the response is posted instead of called.
        let runner = Arc::clone(self.state().task_runner());
        let Some(me) = self.state().self_handle() else {
            return;
        };
        let root = Summator::new(Box::new(move |value: u32| {
            runner.post_task(move || {
                let mut context = lock(&me);
                context.response(value);
            });
        }));
        let init_value = self.init_value;
        self.fibonacci_split(init_value, root);
    }
}

#[test]
fn tree_of_actions() {
    let expected_fibo_results: Vec<u32> = vec![
        0, 1, 1, 2, 3, 5, 8, 13, 21, 34, 55, 89, 144, 233, 377, 610, 987, 1597, 2584, 4181,
    ];
    let actual_fibo_results = Arc::new(Mutex::new(vec![0u32; expected_fibo_results.len()]));
    let waiter = Arc::new(TestCallbackWaiter::new());
    let runner = new_runner();

    // Start all calculations (they will intermix on the same sequential runner).
    for n in 0..expected_fibo_results.len() {
        waiter.attach(1);
        let actual_fibo_results = Arc::clone(&actual_fibo_results);
        let waiter = Arc::clone(&waiter);
        let context_runner = Arc::clone(&runner);
        runner.post_task(move || {
            let callback_results = Arc::clone(&actual_fibo_results);
            let callback_waiter = Arc::clone(&waiter);
            start(TreeOfActionsContext {
                base: TaskRunnerContext::new(
                    Box::new(move |value: u32| {
                        lock(&callback_results)[n] = value;
                        callback_waiter.signal();
                    }),
                    context_runner,
                ),
                init_value: n as u32,
            });
        });
    }
    waiter.wait();
    assert_eq!(*lock(&actual_fibo_results), expected_fibo_results);
}

// This test runs a series of actions returning non-primitive object as a result
// (Status).
struct ActionsWithStatusContext {
    base: TaskRunnerContext<Self, Status>,
    vector: Vec<Status>,
}

impl ActionsWithStatusContext {
    fn pick(&mut self, index: usize) {
        if index < self.vector.len() {
            if self.vector[index].ok() {
                self.schedule(move |context: &mut Self| context.pick(index + 1));
                return;
            }
            let status = self.vector[index].clone();
            self.response(status);
            return;
        }
        self.response(Status::new(error::OUT_OF_RANGE, "All statuses are OK"));
    }
}

impl TaskRunnerContextImpl for ActionsWithStatusContext {
    type Response = Status;

    fn state(&self) -> &TaskRunnerContext<Self, Status> {
        &self.base
    }

    fn state_mut(&mut self) -> &mut TaskRunnerContext<Self, Status> {
        &mut self.base
    }

    fn on_start(&mut self) {
        self.pick(0);
    }
}

#[test]
fn actions_with_status() {
    let test_event = TestEvent::new();
    start(ActionsWithStatusContext {
        base: TaskRunnerContext::new(test_event.cb(), new_runner()),
        vector: vec![
            Status::default(),
            Status::default(),
            Status::default(),
            Status::new(error::CANCELLED, "Cancelled"),
            Status::default(),
            Status::default(),
        ],
    });
    assert_eq!(
        test_event.result(),
        Status::new(error::CANCELLED, "Cancelled")
    );
}

// This test runs a series of actions returning non-primitive non-copyable
// object as a result (StatusOr<std::unique_ptr<...>>).
struct WrappedValue {
    value: i32,
}

type StatusOrPtr = StatusOr<Box<WrappedValue>>;

struct ActionsWithStatusOrContext {
    base: TaskRunnerContext<Self, StatusOrPtr>,
    vector: Vec<StatusOrPtr>,
}

impl ActionsWithStatusOrContext {
    fn pick(&mut self, index: usize) {
        if index < self.vector.len() {
            if self.vector[index].is_err() {
                self.schedule(move |context: &mut Self| context.pick(index + 1));
                return;
            }
            let value = self.vector.swap_remove(index);
            self.response(value);
            return;
        }
        self.response(Err(
            Status::new(error::OUT_OF_RANGE, "All statuses are OK").into()
        ));
    }
}

impl TaskRunnerContextImpl for ActionsWithStatusOrContext {
    type Response = StatusOrPtr;

    fn state(&self) -> &TaskRunnerContext<Self, StatusOrPtr> {
        &self.base
    }

    fn state_mut(&mut self) -> &mut TaskRunnerContext<Self, StatusOrPtr> {
        &mut self.base
    }

    fn on_start(&mut self) {
        self.pick(0);
    }
}

#[test]
fn actions_with_status_or_ptr() {
    const K_I: i32 = 0;
    let mut vector: Vec<StatusOrPtr> = Vec::new();
    for _ in 0..5 {
        vector.push(Err(Status::new(error::CANCELLED, "Cancelled").into()));
    }
    vector.push(Ok(Box::new(WrappedValue { value: K_I })));

    let test_event = TestEvent::new();
    start(ActionsWithStatusOrContext {
        base: TaskRunnerContext::new(test_event.cb(), new_runner()),
        vector,
    });
    let result = match test_event.result() {
        Ok(value) => value,
        Err(error) => panic!("{}", error.message()),
    };
    assert_eq!(result.value, K_I);
}
