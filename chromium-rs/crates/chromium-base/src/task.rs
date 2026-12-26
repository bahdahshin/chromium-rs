// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A single-threaded task queue with its own time.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use crate::time::{Clock, TestClock, Time, TimeDelta, TimeTicks};

type Task = Box<dyn FnOnce()>;
type RemoteTask = Box<dyn FnOnce() + Send>;

/// Identifies a posted task, so that it can be cancelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TaskId(TimeTicks, u64);

#[derive(Default)]
struct Inner {
    tasks: BTreeMap<TaskId, Task>,
    next: u64,
}

/// The tasks that other threads have posted and the queue has not taken yet.
#[derive(Default)]
struct Inbox {
    tasks: Mutex<VecDeque<RemoteTask>>,
    posted: Condvar,
}

impl Inbox {
    fn lock(&self) -> MutexGuard<'_, VecDeque<RemoteTask>> {
        self.tasks.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Posts tasks to a [`TaskQueue`] from any thread. The tasks run on the thread
/// of the queue, the next time that it runs tasks or waits for them.
#[derive(Clone)]
pub struct RemotePoster(Weak<Inbox>);

impl RemotePoster {
    /// Returns false, and drops the task, if the queue is gone.
    pub fn post(&self, task: impl FnOnce() + Send + 'static) -> bool {
        let Some(inbox) = self.0.upgrade() else {
            return false;
        };
        inbox.lock().push_back(Box::new(task));
        inbox.posted.notify_all();
        true
    }
}

/// Runs posted closures in order of time, then of posting. Time only moves in
/// [`TaskQueue::fast_forward_by`]. Clones share the same queue.
///
/// Use this in place of `SequencedTaskRunner` and of timers: a timer is a posted
/// task whose [`TaskId`] is kept, and cancelled to stop it.
#[derive(Clone, Default)]
pub struct TaskQueue {
    clock: TestClock,
    inner: Rc<RefCell<Inner>>,
    inbox: Arc<Inbox>,
    /// How many tasks of other threads were moved into the queue.
    remote_taken: Rc<Cell<u64>>,
}

impl TaskQueue {
    /// Gives a handle that other threads can use to post tasks here.
    pub fn remote_poster(&self) -> RemotePoster {
        RemotePoster(Arc::downgrade(&self.inbox))
    }

    /// Runs the tasks that are due, until at least one of them came from a
    /// [`RemotePoster`]. Waits for that up to `timeout` of real time. Returns
    /// false if none came.
    pub fn run_until_remote_task(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let before = self.remote_taken.get();
        loop {
            self.run_until_idle();
            if self.remote_taken.get() != before {
                return true;
            }
            let mut tasks = self.inbox.lock();
            while tasks.is_empty() {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return false;
                }
                tasks = self
                    .inbox
                    .posted
                    .wait_timeout(tasks, left)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
        }
    }

    /// Moves the tasks of other threads into the queue.
    fn take_remote_tasks(&self) {
        let tasks = std::mem::take(&mut *self.inbox.lock());
        for task in tasks {
            self.remote_taken.set(self.remote_taken.get() + 1);
            self.post(task);
        }
    }

    pub fn post(&self, task: impl FnOnce() + 'static) -> TaskId {
        self.post_delayed(TimeDelta::ZERO, task)
    }

    pub fn post_delayed(&self, delay: TimeDelta, task: impl FnOnce() + 'static) -> TaskId {
        let due = self.now_ticks() + delay.max(TimeDelta::ZERO);
        let mut inner = self.inner.borrow_mut();
        let id = TaskId(due, inner.next);
        inner.next += 1;
        inner.tasks.insert(id, Box::new(task));
        id
    }

    /// Returns false if the task has already run or been cancelled.
    pub fn cancel(&self, id: TaskId) -> bool {
        // Dropped after the borrow ends, since dropping can use the queue.
        let task = self.inner.borrow_mut().tasks.remove(&id);
        task.is_some()
    }

    pub fn is_pending(&self, id: TaskId) -> bool {
        self.inner.borrow().tasks.contains_key(&id)
    }

    pub fn pending_count(&self) -> usize {
        self.take_remote_tasks();
        self.inner.borrow().tasks.len()
    }

    /// Runs every task that is due now, including ones they post.
    pub fn run_until_idle(&self) {
        self.fast_forward_by(TimeDelta::ZERO);
    }

    /// Moves time forward, running tasks as they become due.
    pub fn fast_forward_by(&self, delta: TimeDelta) {
        let end = self.now_ticks() + delta;
        while let Some((id, task)) = self.pop_due(end) {
            if id.0 > self.now_ticks() {
                self.clock.advance(id.0 - self.now_ticks());
            }
            task();
        }
        if end > self.now_ticks() {
            self.clock.advance(end - self.now_ticks());
        }
    }

    fn pop_due(&self, end: TimeTicks) -> Option<(TaskId, Task)> {
        self.take_remote_tasks();
        let mut inner = self.inner.borrow_mut();
        let first = inner.tasks.first_entry()?;
        (first.key().0 <= end).then(|| first.remove_entry())
    }
}

/// `base::RunLoop`: runs tasks until it is told to quit. Moves time forward when
/// only delayed tasks are left, like `TaskEnvironment` with `MOCK_TIME`.
#[derive(Clone, Default)]
pub struct RunLoop(Rc<Cell<bool>>);

impl RunLoop {
    /// `QuitClosure()`. May also be called before [`RunLoop::run`].
    pub fn quit_closure(&self) -> impl Fn() + 'static {
        let quit = self.0.clone();
        move || quit.set(true)
    }

    /// Returns false if no tasks are left and nothing asked to quit. In C++ this
    /// would wait forever.
    pub fn run(&self, queue: &TaskQueue) -> bool {
        while !self.0.get() {
            let Some((id, task)) = queue.pop_due(TimeTicks::MAX) else {
                return false;
            };
            if id.0 > queue.now_ticks() {
                queue.clock.advance(id.0 - queue.now_ticks());
            }
            task();
        }
        true
    }
}

impl Clock for TaskQueue {
    fn now(&self) -> Time {
        self.clock.now()
    }
    fn now_ticks(&self) -> TimeTicks {
        self.clock.now_ticks()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_in_time_order_and_cancels() {
        let queue = TaskQueue::default();
        let log = Rc::new(RefCell::new(Vec::new()));
        let add = |n: i32| {
            let log = log.clone();
            move || log.borrow_mut().push(n)
        };
        queue.post_delayed(TimeDelta::from_secs(2), add(3));
        queue.post(add(1));
        queue.post(add(2));
        let cancelled = queue.post_delayed(TimeDelta::from_secs(1), add(9));
        assert!(queue.cancel(cancelled));
        assert!(!queue.cancel(cancelled));
        queue.run_until_idle();
        assert_eq!(vec![1, 2], *log.borrow());
        queue.fast_forward_by(TimeDelta::from_secs(2));
        assert_eq!(vec![1, 2, 3], *log.borrow());
        assert_eq!(0, queue.pending_count());
    }

    #[test]
    fn tasks_can_post_tasks() {
        let queue = TaskQueue::default();
        let start = queue.now_ticks();
        let seen = Rc::new(RefCell::new(None));
        let (inner_queue, inner_seen) = (queue.clone(), seen.clone());
        queue.post_delayed(TimeDelta::from_secs(1), move || {
            let clock = inner_queue.clone();
            inner_queue.post_delayed(TimeDelta::from_secs(1), move || {
                *inner_seen.borrow_mut() = Some(clock.now_ticks());
            });
        });
        queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(Some(start + TimeDelta::from_secs(2)), *seen.borrow());
    }

    #[test]
    fn other_threads_can_post() {
        let queue = TaskQueue::default();
        let poster = queue.remote_poster();
        let owner = std::thread::current().id();
        let (sender, receiver) = std::sync::mpsc::channel();
        let thread = std::thread::spawn({
            let poster = poster.clone();
            move || {
                for n in 0..3 {
                    let sender = sender.clone();
                    assert!(poster.post(move || {
                        assert_eq!(owner, std::thread::current().id());
                        sender.send(n).unwrap_or_else(|_| panic!("open"));
                    }));
                }
            }
        });
        assert!(queue.run_until_remote_task(Duration::from_secs(60)));
        assert!(thread.join().is_ok());
        queue.run_until_idle();
        assert_eq!(vec![0, 1, 2], receiver.try_iter().collect::<Vec<_>>());
        assert!(!queue.run_until_remote_task(Duration::ZERO));

        drop(queue);
        assert!(!poster.post(|| unreachable!()));
    }

    #[test]
    fn remote_task_counts_as_pending() {
        let queue = TaskQueue::default();
        assert!(queue.remote_poster().post(|| {}));
        assert_eq!(1, queue.pending_count());
        queue.run_until_idle();
        assert_eq!(0, queue.pending_count());
    }

    #[test]
    fn run_loop_stops_when_told() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        assert!(!run_loop.run(&queue));
        queue.post_delayed(TimeDelta::from_secs(9), run_loop.quit_closure());
        queue.post_delayed(TimeDelta::from_secs(10), || unreachable!());
        assert!(run_loop.run(&queue));
        assert_eq!(1, queue.pending_count());
    }
}
