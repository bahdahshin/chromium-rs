// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/serial_runner.{h,cc}`.
//!
//! The bound functions run one after another on the [`TaskQueue`] that
//! [`SerialRunner::run`] is called on. The first one runs on the stack of the
//! caller, and each later one runs in a task of the queue. The done callback
//! always runs in a task, never on the stack of `run`. Dropping the
//! [`SerialRunner`] stops the series: no later function runs, and the done
//! callback is dropped without running.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use media_base_s5::pipeline_status::{PipelineStatus, PipelineStatusCallback};

/// `SerialRunner::BoundClosure`: a function that runs a closure when it is
/// given one, and then the closure is the continuation.
pub type BoundClosure = Box<dyn FnOnce(Box<dyn FnOnce()>)>;

/// `SerialRunner::BoundPipelineStatusCallback`: a function that receives the
/// callback to run with its status when it is done.
pub type BoundPipelineStatusCallback = Box<dyn FnOnce(PipelineStatusCallback)>;

/// `SerialRunner::Queue`: the bound functions to run in order.
#[derive(Default)]
pub struct Queue {
    bound_fns: VecDeque<BoundPipelineStatusCallback>,
}

impl Queue {
    /// `SerialRunner::Queue::Queue`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SerialRunner::Queue::Push(base::OnceClosure)`: runs `closure`, then
    /// reports the OK status.
    pub fn push_closure(&mut self, closure: Box<dyn FnOnce()>) {
        self.bound_fns
            .push_back(Box::new(move |status_cb: PipelineStatusCallback| {
                closure();
                status_cb(PipelineStatus::default());
            }));
    }

    /// `SerialRunner::Queue::Push(BoundClosure)`: runs the bound closure, which
    /// continues with a closure that reports the OK status.
    pub fn push_bound_closure(&mut self, bound_closure: BoundClosure) {
        self.bound_fns
            .push_back(Box::new(move |status_cb: PipelineStatusCallback| {
                bound_closure(Box::new(move || status_cb(PipelineStatus::default())));
            }));
    }

    /// `SerialRunner::Queue::Push(BoundPipelineStatusCallback)`.
    pub fn push_bound_status(&mut self, bound_status_cb: BoundPipelineStatusCallback) {
        self.bound_fns.push_back(bound_status_cb);
    }

    /// `SerialRunner::Queue::Pop`.
    fn pop(&mut self) -> Option<BoundPipelineStatusCallback> {
        self.bound_fns.pop_front()
    }

    /// `SerialRunner::Queue::empty`.
    pub fn is_empty(&self) -> bool {
        self.bound_fns.is_empty()
    }
}

/// The state that the posted continuations reach through a `Weak`.
struct State {
    /// `task_runner_`: the queue that the series runs on.
    task_queue: TaskQueue,
    /// `bound_fns_`.
    bound_fns: Queue,
    /// `done_cb_`. Taken when it runs.
    done_cb: Option<PipelineStatusCallback>,
}

/// `media::SerialRunner`: runs a series of bound functions in order. Dropping
/// it cancels the rest of the series.
pub struct SerialRunner {
    state: Rc<RefCell<State>>,
}

impl SerialRunner {
    /// `SerialRunner::Run`. The first bound function runs before this returns,
    /// unless the queue is empty, in which case `done_cb` is posted.
    pub fn run(
        task_queue: TaskQueue,
        bound_fns: Queue,
        done_cb: PipelineStatusCallback,
    ) -> Box<Self> {
        let state = Rc::new(RefCell::new(State {
            task_queue,
            bound_fns,
            done_cb: Some(done_cb),
        }));
        let runner = Box::new(Self {
            state: Rc::clone(&state),
        });
        let weak = Rc::downgrade(&state);
        // Respect both cancellation and calling stack guarantees for |done_cb|
        // when empty.
        let is_empty = state.borrow().bound_fns.is_empty();
        if is_empty {
            let task_queue = state.borrow().task_queue.clone();
            task_queue.post(move || run_next_in_series(&weak, PipelineStatus::default()));
            return runner;
        }
        drop(state);
        run_next_in_series(&Rc::downgrade(&runner.state), PipelineStatus::default());
        runner
    }
}

/// `SerialRunner::RunNextInSeries`. Does nothing once the runner is gone, as
/// the C++ weak pointers do.
fn run_next_in_series(weak: &Weak<RefCell<State>>, last_status: PipelineStatus) {
    let Some(state) = weak.upgrade() else {
        return;
    };

    // Take what runs next, then release the borrow before anything runs.
    let (next, done) = {
        let mut guard = state.borrow_mut();
        if guard.bound_fns.is_empty() || !last_status.is_ok() {
            (None, guard.done_cb.take())
        } else {
            (guard.bound_fns.pop(), None)
        }
    };

    if let Some(done_cb) = done {
        done_cb(last_status);
        return;
    }
    let Some(bound_fn) = next else {
        return;
    };

    let task_queue = state.borrow().task_queue.clone();
    let weak_next = Rc::downgrade(&state);
    let status_cb: PipelineStatusCallback = Box::new(move |status: PipelineStatus| {
        // `RunOnTaskRunner`: always posted, so the next function never runs on
        // the stack of the one before it.
        let weak_next = weak_next.clone();
        task_queue.post(move || run_next_in_series(&weak_next, status));
    });
    bound_fn(status_cb);
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s4::status::TypedStatus;
    use media_base_s5::pipeline_status::{PipelineStatusCodes, PipelineStatusTraits};
    use std::cell::Cell;

    fn status_of(code: PipelineStatusCodes) -> PipelineStatus {
        TypedStatus::<PipelineStatusTraits>::from_code(code)
    }

    /// The outcome of one series: which bound functions ran, and the done
    /// callback's status if it ran.
    struct Outcome {
        called: Vec<Rc<Cell<bool>>>,
        done_called: Rc<Cell<bool>>,
        done_status: Rc<RefCell<Option<PipelineStatus>>>,
    }

    struct Fixture {
        queue: TaskQueue,
        fns: Queue,
        called: Vec<Rc<Cell<bool>>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                fns: Queue::new(),
                called: Vec::new(),
            }
        }

        /// A bound function that runs its callback with `status`.
        fn push_bound_function(&mut self, status: PipelineStatus) {
            let flag = Rc::new(Cell::new(false));
            self.called.push(Rc::clone(&flag));
            self.fns.push_bound_status(Box::new(move |status_cb| {
                flag.set(true);
                status_cb(status);
            }));
        }

        fn push_bound_closure(&mut self) {
            let flag = Rc::new(Cell::new(false));
            self.called.push(Rc::clone(&flag));
            self.fns.push_bound_closure(Box::new(move |done_cb| {
                flag.set(true);
                done_cb();
            }));
        }

        fn push_closure(&mut self) {
            let flag = Rc::new(Cell::new(false));
            self.called.push(Rc::clone(&flag));
            self.fns.push_closure(Box::new(move || flag.set(true)));
        }

        /// A bound function that drops the runner. The runner is held in
        /// `holder` so that the function can reach it.
        fn push_cancellation(&mut self, holder: Rc<RefCell<Option<Box<SerialRunner>>>>) {
            let queue = self.queue.clone();
            self.fns.push_bound_status(Box::new(move |status_cb| {
                // Tasks run by the runner shouldn't reset it, so the reset is posted.
                let holder = Rc::clone(&holder);
                queue.post(move || {
                    holder.borrow_mut().take();
                });
                status_cb(PipelineStatus::default());
            }));
        }

        /// Runs the series and returns what happened.
        fn run(self, holder: Option<Rc<RefCell<Option<Box<SerialRunner>>>>>) -> Outcome {
            let done_called = Rc::new(Cell::new(false));
            let done_status: Rc<RefCell<Option<PipelineStatus>>> = Rc::new(RefCell::new(None));
            let done_called_cb = Rc::clone(&done_called);
            let done_status_cb = Rc::clone(&done_status);
            let done: PipelineStatusCallback = Box::new(move |status| {
                done_called_cb.set(true);
                *done_status_cb.borrow_mut() = Some(status);
            });
            let runner = SerialRunner::run(self.queue.clone(), self.fns, done);
            // The runner lives until the series has run, unless a bound function
            // has already dropped it through the holder.
            let _alive = match holder {
                Some(holder) => {
                    *holder.borrow_mut() = Some(runner);
                    None
                }
                None => Some(runner),
            };
            self.queue.run_until_idle();
            Outcome {
                called: self.called,
                done_called,
                done_status,
            }
        }
    }

    #[test]
    fn empty() {
        let outcome = Fixture::new().run(None);
        assert!(outcome.done_called.get());
        assert_eq!(
            *outcome.done_status.borrow(),
            Some(PipelineStatus::default())
        );
    }

    #[test]
    fn single() {
        let mut fixture = Fixture::new();
        fixture.push_bound_function(PipelineStatus::default());
        let outcome = fixture.run(None);
        assert!(outcome.called[0].get());
        assert!(outcome.done_called.get());
        assert_eq!(
            *outcome.done_status.borrow(),
            Some(PipelineStatus::default())
        );
    }

    #[test]
    fn single_error() {
        let mut fixture = Fixture::new();
        fixture.push_bound_function(status_of(PipelineStatusCodes::PipelineErrorAbort));
        let outcome = fixture.run(None);
        assert!(outcome.called[0].get());
        assert!(outcome.done_called.get());
        assert_eq!(
            outcome.done_status.borrow().as_ref().and_then(|s| s.code()),
            Some(PipelineStatusCodes::PipelineErrorAbort)
        );
    }

    #[test]
    fn single_cancel() {
        let holder = Rc::new(RefCell::new(None));
        let mut fixture = Fixture::new();
        fixture.push_bound_function(PipelineStatus::default());
        fixture.push_cancellation(Rc::clone(&holder));
        let outcome = fixture.run(Some(holder));
        assert!(outcome.called[0].get());
        assert!(!outcome.done_called.get());
    }

    #[test]
    fn multiple() {
        let mut fixture = Fixture::new();
        fixture.push_bound_function(PipelineStatus::default());
        fixture.push_bound_function(PipelineStatus::default());
        let outcome = fixture.run(None);
        assert!(outcome.called[0].get());
        assert!(outcome.called[1].get());
        assert!(outcome.done_called.get());
        assert_eq!(
            *outcome.done_status.borrow(),
            Some(PipelineStatus::default())
        );
    }

    #[test]
    fn multiple_error() {
        let mut fixture = Fixture::new();
        fixture.push_bound_function(status_of(PipelineStatusCodes::PipelineErrorAbort));
        fixture.push_bound_function(PipelineStatus::default());
        let outcome = fixture.run(None);
        assert!(outcome.called[0].get());
        // A bad status cancels remaining work.
        assert!(!outcome.called[1].get());
        assert!(outcome.done_called.get());
        assert_eq!(
            outcome.done_status.borrow().as_ref().and_then(|s| s.code()),
            Some(PipelineStatusCodes::PipelineErrorAbort)
        );
    }

    #[test]
    fn multiple_cancel() {
        let holder = Rc::new(RefCell::new(None));
        let mut fixture = Fixture::new();
        fixture.push_bound_function(PipelineStatus::default());
        fixture.push_cancellation(Rc::clone(&holder));
        fixture.push_bound_function(PipelineStatus::default());
        let outcome = fixture.run(Some(holder));
        assert!(outcome.called[0].get());
        assert!(!outcome.called[1].get());
        assert!(!outcome.done_called.get());
    }

    #[test]
    fn bound_closure() {
        let mut fixture = Fixture::new();
        fixture.push_bound_closure();
        let outcome = fixture.run(None);
        assert!(outcome.called[0].get());
        assert!(outcome.done_called.get());
        assert_eq!(
            *outcome.done_status.borrow(),
            Some(PipelineStatus::default())
        );
    }

    #[test]
    fn closure() {
        let mut fixture = Fixture::new();
        fixture.push_closure();
        let outcome = fixture.run(None);
        assert!(outcome.called[0].get());
        assert!(outcome.done_called.get());
        assert_eq!(
            *outcome.done_status.borrow(),
            Some(PipelineStatus::default())
        );
    }

    /// `SerialRunnerTest::RunBoundFunction` and `DoneCallback`: only the first
    /// bound function runs on the stack of `run`, and the done callback never
    /// does.
    #[test]
    fn only_the_first_function_runs_inside_run() {
        let inside_run = Rc::new(Cell::new(false));
        let calls_inside_run: Rc<RefCell<Vec<bool>>> = Rc::new(RefCell::new(Vec::new()));
        let done_inside_run: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
        let queue = TaskQueue::default();
        let mut fns = Queue::new();
        for _ in 0..2 {
            let inside_run = Rc::clone(&inside_run);
            let calls = Rc::clone(&calls_inside_run);
            fns.push_bound_status(Box::new(move |status_cb| {
                calls.borrow_mut().push(inside_run.get());
                status_cb(PipelineStatus::default());
            }));
        }
        let done_flag = Rc::clone(&inside_run);
        let done_seen = Rc::clone(&done_inside_run);
        let done: PipelineStatusCallback = Box::new(move |_| {
            *done_seen.borrow_mut() = Some(done_flag.get());
        });

        inside_run.set(true);
        let _runner = SerialRunner::run(queue.clone(), fns, done);
        inside_run.set(false);
        queue.run_until_idle();

        assert_eq!(*calls_inside_run.borrow(), vec![true, false]);
        assert_eq!(*done_inside_run.borrow(), Some(false));
    }

    #[test]
    fn first_function_runs_before_run_returns() {
        let mut fixture = Fixture::new();
        fixture.push_bound_function(PipelineStatus::default());
        let flag = Rc::clone(&fixture.called[0]);
        let done_called = Rc::new(Cell::new(false));
        let done_flag = Rc::clone(&done_called);
        let done: PipelineStatusCallback = Box::new(move |_| done_flag.set(true));
        let queue = fixture.queue.clone();
        let _runner = SerialRunner::run(queue.clone(), fixture.fns, done);
        assert!(flag.get());
        assert!(!done_called.get());
        queue.run_until_idle();
        assert!(done_called.get());
    }
}
