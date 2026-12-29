// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/queued_task_poster.{h,cc}`.
//!
//! A [`QueuedTaskPoster`] takes closures on the thread of its source queue and
//! runs them in order on a target queue. The closures are moved to the target in
//! batches, so the target sees them in the order they were added, with other
//! tasks of the target kept in place.
//!
//! The C++ class takes the current default task runner on the first `AddTask`.
//! Here the caller gives the source queue to each `add_task` call, and the
//! first one is kept.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

type Closure = Box<dyn FnOnce()>;

/// The state that the posted transfer task reaches through a `Weak` pointer.
struct PosterState {
    /// The queue that the transfer task is posted to. Set by the first
    /// `add_task` call.
    source_task_runner: Option<TaskQueue>,
    target_task_runner: TaskQueue,
    task_queue: VecDeque<Closure>,
    transfer_task_scheduled: bool,
}

/// Queues closures that are added on the source queue, and runs them on the
/// target queue in the order they were added.
pub struct QueuedTaskPoster {
    state: Rc<RefCell<PosterState>>,
}

impl QueuedTaskPoster {
    /// `QueuedTaskPoster(target_task_runner)`.
    pub fn new(target_task_runner: TaskQueue) -> Self {
        Self {
            state: Rc::new(RefCell::new(PosterState {
                source_task_runner: None,
                target_task_runner,
                task_queue: VecDeque::new(),
                transfer_task_scheduled: false,
            })),
        }
    }

    /// `AddTask(base::OnceClosure closure)`. `source` is the queue of the
    /// calling thread, which is kept from the first call on.
    pub fn add_task(&self, source: &TaskQueue, closure: impl FnOnce() + 'static) {
        let schedule = {
            let mut state = self.state.borrow_mut();
            if state.source_task_runner.is_none() {
                state.source_task_runner = Some(source.clone());
            }
            state.task_queue.push_back(Box::new(closure));
            if state.transfer_task_scheduled {
                None
            } else {
                state.transfer_task_scheduled = true;
                state.source_task_runner.clone()
            }
        };
        // Posted after the borrow ends. Posting does not run any task.
        if let Some(source_task_runner) = schedule {
            let weak = Rc::downgrade(&self.state);
            source_task_runner.post(move || transfer_task_queue(&weak));
        }
    }
}

/// `TransferTaskQueue()`. It moves the queued closures to the target queue,
/// where they run in one task. Does nothing if the poster is gone.
fn transfer_task_queue(state: &Weak<RefCell<PosterState>>) {
    let Some(state) = state.upgrade() else {
        return;
    };
    let (queue_to_transfer, target) = {
        let mut state = state.borrow_mut();
        debug_assert!(state.transfer_task_scheduled);
        state.transfer_task_scheduled = false;
        (
            std::mem::take(&mut state.task_queue),
            state.target_task_runner.clone(),
        )
    };
    target.post(move || consume_task_queue(queue_to_transfer));
}

/// `ConsumeTaskQueue()`: runs the closures in order, each one removed after it
/// has run.
fn consume_task_queue(mut queue: VecDeque<Closure>) {
    while let Some(task) = queue.pop_front() {
        task();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Fixture {
        main: TaskQueue,
        target: TaskQueue,
        poster: QueuedTaskPoster,
        current_execution_order: Rc<Cell<i32>>,
        sequence_started: Rc<Cell<bool>>,
    }

    impl Fixture {
        fn new() -> Self {
            let main = TaskQueue::default();
            let target = TaskQueue::default();
            let poster = QueuedTaskPoster::new(target.clone());
            Self {
                main,
                target,
                poster,
                current_execution_order: Rc::new(Cell::new(0)),
                sequence_started: Rc::new(Cell::new(false)),
            }
        }

        fn set_sequence_started_closure(&self, started: bool) -> impl FnOnce() + 'static {
            let sequence_started = self.sequence_started.clone();
            move || sequence_started.set(started)
        }

        fn assert_execution_order_closure(&self, order: i32) -> impl FnOnce() + 'static {
            let current = self.current_execution_order.clone();
            move || {
                assert_eq!(current.get() + 1, order);
                current.set(current.get() + 1);
            }
        }

        fn assert_sequence_not_started_closure(&self) -> impl FnOnce() + 'static {
            let sequence_started = self.sequence_started.clone();
            move || assert!(!sequence_started.get())
        }

        fn add_task(&self, closure: impl FnOnce() + 'static) {
            self.poster.add_task(&self.main, closure);
        }

        fn post_to_target(&self, closure: impl FnOnce() + 'static) {
            self.target.post(closure);
        }

        /// `RunUntilPosterDone()`: adds a task that finishes on the main queue,
        /// then runs both queues until that task has run.
        fn run_until_poster_done(&self) {
            let done = Rc::new(Cell::new(false));
            let main = self.main.clone();
            let done_for_task = done.clone();
            self.add_task(move || {
                main.post(move || done_for_task.set(true));
            });
            self.main.run_until_idle();
            self.target.run_until_idle();
            self.main.run_until_idle();
            assert!(done.get());
        }
    }

    #[test]
    fn test_task_order() {
        let fixture = Fixture::new();
        fixture.add_task(fixture.assert_execution_order_closure(1));
        fixture.add_task(fixture.assert_execution_order_closure(2));
        fixture.add_task(fixture.assert_execution_order_closure(3));
        fixture.add_task(fixture.assert_execution_order_closure(4));
        fixture.add_task(fixture.assert_execution_order_closure(5));
        fixture.run_until_poster_done();
        assert_eq!(fixture.current_execution_order.get(), 5);
    }

    #[test]
    fn test_task_sequence_not_interfered() {
        let fixture = Fixture::new();
        fixture.post_to_target(fixture.assert_sequence_not_started_closure());
        fixture.add_task(fixture.set_sequence_started_closure(true));
        fixture.post_to_target(fixture.assert_sequence_not_started_closure());
        fixture.add_task(fixture.assert_execution_order_closure(1));
        fixture.post_to_target(fixture.assert_sequence_not_started_closure());
        fixture.add_task(fixture.assert_execution_order_closure(2));
        fixture.post_to_target(fixture.assert_sequence_not_started_closure());
        fixture.add_task(fixture.assert_execution_order_closure(3));
        fixture.post_to_target(fixture.assert_sequence_not_started_closure());
        fixture.add_task(fixture.assert_execution_order_closure(4));
        fixture.post_to_target(fixture.assert_sequence_not_started_closure());
        fixture.add_task(fixture.assert_execution_order_closure(5));
        fixture.post_to_target(fixture.assert_sequence_not_started_closure());
        fixture.add_task(fixture.set_sequence_started_closure(false));
        fixture.post_to_target(fixture.assert_sequence_not_started_closure());
        fixture.run_until_poster_done();
        assert_eq!(fixture.current_execution_order.get(), 5);
    }

    #[test]
    fn test_using_poster_in_multiple_tasks() {
        let fixture = Fixture::new();
        fixture.add_task(fixture.assert_execution_order_closure(1));
        fixture.add_task(fixture.assert_execution_order_closure(2));
        fixture.add_task(fixture.assert_execution_order_closure(3));
        fixture.run_until_poster_done();
        assert_eq!(fixture.current_execution_order.get(), 3);

        fixture.add_task(fixture.assert_execution_order_closure(4));
        fixture.add_task(fixture.assert_execution_order_closure(5));
        fixture.add_task(fixture.assert_execution_order_closure(6));
        fixture.run_until_poster_done();
        assert_eq!(fixture.current_execution_order.get(), 6);
    }

    #[test]
    fn closures_are_dropped_when_the_poster_is_gone() {
        let fixture = Fixture::new();
        let ran = Rc::new(Cell::new(false));
        let ran_for_task = ran.clone();
        fixture.add_task(move || ran_for_task.set(true));
        let Fixture {
            main,
            target,
            poster,
            ..
        } = fixture;
        drop(poster);
        main.run_until_idle();
        target.run_until_idle();
        assert!(!ran.get());
    }
}
