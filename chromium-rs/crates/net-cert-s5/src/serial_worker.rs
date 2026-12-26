// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/serial_worker.h` and `net/dns/serial_worker.cc`.
//!
//! [`SerialWorker`] runs one work item at a time on a thread pool, and then
//! runs its follow-up and its completion on the origin thread. If work is
//! requested while it runs, the work runs again once it finishes. A failed run
//! is retried with an exponential back-off.
//!
//! The C++ thread pool is [`ThreadPool`]. The origin thread is a
//! [`chromium_base::task::TaskQueue`], and the retry timer is a delayed task of
//! that queue. The queue is `'static`, because the posted tasks and the
//! back-off entry must outlive the call that creates the worker. The C++
//! `WeakPtr` is `Weak`, so a task that runs after the worker is dropped does
//! nothing.
//!
//! The hooks that a subclass overrides in C++ are [`SerialWorkerHooks`]. They
//! are called with no `RefCell` borrow held, so a hook may call back into the
//! worker.

use std::cell::{Ref, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use net_base_s3::backoff_entry::{BackoffEntry, Policy};

/// `SerialWorker::WorkItem`. The work runs on the thread pool. `followup_work`
/// runs on the origin thread after `do_work`.
pub trait WorkItem {
    /// `DoWork()`. Runs on the thread pool.
    fn do_work(&mut self);

    /// `FollowupWork(closure)`. Runs on the origin thread, and passes the item
    /// back to `closure` when it is done. The C++ default calls `closure` at
    /// once, which an implementation does with `closure(self)`.
    fn followup_work(self: Box<Self>, closure: Box<dyn FnOnce(Box<dyn WorkItem>)>);
}

/// The thread pool, `base::ThreadPool::PostTaskAndReplyWithResult`. `work` runs
/// on the pool, and `reply` runs on the origin thread with its result.
pub trait ThreadPool {
    fn post_task_and_reply(
        &self,
        work: Box<dyn FnOnce() -> Box<dyn WorkItem>>,
        reply: Box<dyn FnOnce(Box<dyn WorkItem>)>,
    );
}

/// A thread pool that runs the work as a task of the origin queue. `reply` is a
/// later task of the same queue. Only one thread is used, so the work runs when
/// the queue runs, and never at the same time as the origin thread.
pub struct QueueThreadPool {
    queue: &'static TaskQueue,
}

impl QueueThreadPool {
    pub fn new(queue: &'static TaskQueue) -> Self {
        Self { queue }
    }
}

impl ThreadPool for QueueThreadPool {
    fn post_task_and_reply(
        &self,
        work: Box<dyn FnOnce() -> Box<dyn WorkItem>>,
        reply: Box<dyn FnOnce(Box<dyn WorkItem>)>,
    ) {
        let queue = self.queue;
        self.queue.post(move || {
            let item = work();
            queue.post(move || reply(item));
        });
    }
}

/// The overrides of a `SerialWorker` subclass.
pub trait SerialWorkerHooks {
    /// `CreateWorkItem()`. Runs on the origin thread.
    fn create_work_item(&self) -> Box<dyn WorkItem>;

    /// `OnWorkFinished(work_item)`. Runs on the origin thread. It returns true
    /// on success.
    fn on_work_finished(&self, work_item: Box<dyn WorkItem>) -> bool;
}

/// The default back-off policy, `kDefaultBackoffPolicy`.
pub static DEFAULT_BACKOFF_POLICY: Policy = Policy {
    num_errors_to_ignore: 0,
    initial_delay_ms: 5000,
    multiply_factor: 2.0,
    jitter_factor: 0.0,
    maximum_backoff_ms: -1,
    entry_lifetime_ms: -1,
    always_use_initial_delay: false,
};

/// `SerialWorker::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// `kCancelled`.
    Cancelled,
    /// `kIdle`.
    Idle,
    /// `kWorking`: `DoWork` is posted to the pool, until the work is finished.
    Working,
    /// `kPending`: `WorkNow` was called while working, so the work must run
    /// again.
    Pending,
}

/// The state that the posted tasks reach through a `Weak`.
struct Inner {
    state: State,
    /// `max_number_of_retries_`.
    max_number_of_retries: i32,
    backoff_entry: BackoffEntry<'static>,
    /// `retry_timer_`: the delayed task that runs `WorkNowInternal`, if any.
    retry_timer: Option<TaskId>,
    queue: &'static TaskQueue,
    pool: Rc<dyn ThreadPool>,
    hooks: Rc<dyn SerialWorkerHooks>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // The C++ destructor destroys `retry_timer_`, which cancels the timer.
        // Here the delayed task is removed from the queue, so it never runs.
        if let Some(id) = self.retry_timer.take() {
            self.queue.cancel(id);
        }
    }
}

/// `net::SerialWorker`.
pub struct SerialWorker {
    inner: Rc<RefCell<Inner>>,
}

/// `base::WeakPtr<SerialWorker>`. It upgrades to the worker while the worker
/// is alive, and the posted tasks hold the same kind of pointer.
#[derive(Clone)]
pub struct WeakSerialWorker {
    inner: Weak<RefCell<Inner>>,
}

impl WeakSerialWorker {
    /// `get()`: the worker, or `None` once it has been dropped.
    pub fn upgrade(&self) -> Option<SerialWorker> {
        self.inner.upgrade().map(|inner| SerialWorker { inner })
    }
}

impl SerialWorker {
    /// `SerialWorker(max_number_of_retries, backoff_policy)`. The policy is
    /// `None` for the default policy. The queue is the origin thread, and it
    /// also gives the clock of the back-off.
    pub fn new(
        queue: &'static TaskQueue,
        pool: Rc<dyn ThreadPool>,
        hooks: Rc<dyn SerialWorkerHooks>,
        max_number_of_retries: i32,
        backoff_policy: Option<&'static Policy>,
    ) -> Self {
        let policy = backoff_policy.unwrap_or(&DEFAULT_BACKOFF_POLICY);
        let inner = Rc::new(RefCell::new(Inner {
            state: State::Idle,
            max_number_of_retries,
            backoff_entry: BackoffEntry::with_clock(policy, Some(queue)),
            retry_timer: None,
            queue,
            pool,
            hooks,
        }));
        Self { inner }
    }

    /// `WorkNow()`. Unless work is already scheduled, it runs `DoWork` on the
    /// pool. This is not a retry, so the failure count is reset, and a pending
    /// retry is cancelled.
    pub fn work_now(&self) {
        {
            let mut inner = self.inner.borrow_mut();
            inner.backoff_entry.reset();
            if let Some(id) = inner.retry_timer.take() {
                inner.queue.cancel(id);
            }
        }
        work_now_internal(&self.inner);
    }

    /// `Cancel()`. No more jobs are scheduled.
    pub fn cancel(&self) {
        self.inner.borrow_mut().state = State::Cancelled;
    }

    /// `IsCancelled()`.
    pub fn is_cancelled(&self) -> bool {
        self.inner.borrow().state == State::Cancelled
    }

    /// `GetBackoffEntryForTesting()`.
    pub fn backoff_entry_for_testing(&self) -> Ref<'_, BackoffEntry<'static>> {
        Ref::map(self.inner.borrow(), |inner| &inner.backoff_entry)
    }

    /// `GetFailureCount()`.
    pub fn failure_count(&self) -> i32 {
        self.inner.borrow().backoff_entry.failure_count()
    }

    /// `GetBackoffEntryForTesting().GetTimeUntilRelease()`.
    pub fn time_until_release(&self) -> TimeDelta {
        self.inner.borrow().backoff_entry.get_time_until_release()
    }

    /// `GetRetryTimerForTesting().IsRunning()`. The C++ method returns the
    /// timer, and the tests only call `IsRunning` on it.
    pub fn retry_timer_is_running(&self) -> bool {
        self.inner.borrow().retry_timer.is_some()
    }

    /// `AsWeakPtr()`. It is protected in C++, for subclasses. This port has no
    /// subclasses, so it is public.
    pub fn as_weak_ptr(&self) -> WeakSerialWorker {
        WeakSerialWorker {
            inner: Rc::downgrade(&self.inner),
        }
    }
}

/// `WorkNowInternal()`.
fn work_now_internal(this: &Rc<RefCell<Inner>>) {
    let state = this.borrow().state;
    match state {
        State::Idle => {
            let hooks = Rc::clone(&this.borrow().hooks);
            let item = hooks.create_work_item();
            this.borrow_mut().state = State::Working;
            post_do_work(this, item);
        }
        State::Working => {
            // Remember to read again after `DoWork()` finishes.
            this.borrow_mut().state = State::Pending;
        }
        State::Cancelled | State::Pending => {}
    }
}

/// Posts `DoWork` for `item` to the pool. Its reply is `OnDoWorkFinished`.
fn post_do_work(this: &Rc<RefCell<Inner>>, item: Box<dyn WorkItem>) {
    let pool = Rc::clone(&this.borrow().pool);
    let weak = Rc::downgrade(this);
    pool.post_task_and_reply(
        Box::new(move || {
            let mut item = item;
            item.do_work();
            item
        }),
        Box::new(move |item| {
            if let Some(this) = weak.upgrade() {
                on_do_work_finished(&this, item);
            }
        }),
    );
}

/// `OnDoWorkFinished()`. It runs on the origin thread after `DoWork`.
fn on_do_work_finished(this: &Rc<RefCell<Inner>>, item: Box<dyn WorkItem>) {
    let state = this.borrow().state;
    match state {
        State::Cancelled => {}
        State::Working => {
            // The follow-up may run at once, so no borrow may be held here.
            let weak = Rc::downgrade(this);
            item.followup_work(Box::new(move |item| {
                if let Some(this) = weak.upgrade() {
                    on_followup_work_finished(&this, item);
                }
            }));
        }
        State::Pending => rerun_work(this, item),
        State::Idle => debug_assert!(false, "OnDoWorkFinished while idle"),
    }
}

/// `OnFollowupWorkFinished()`. It runs on the origin thread after the follow-up.
fn on_followup_work_finished(this: &Rc<RefCell<Inner>>, item: Box<dyn WorkItem>) {
    let state = this.borrow().state;
    match state {
        State::Cancelled => {}
        State::Working => {
            this.borrow_mut().state = State::Idle;
            let hooks = Rc::clone(&this.borrow().hooks);
            // The hook runs with no borrow held, because it may call back.
            let success = hooks.on_work_finished(item);

            let mut inner = this.borrow_mut();
            if success || inner.backoff_entry.failure_count() >= inner.max_number_of_retries {
                inner.backoff_entry.reset();
            } else {
                inner.backoff_entry.inform_of_request(false);
                // Try again after a delay. The timer runs `WorkNowInternal`, not
                // `WorkNow`, so the failure count is kept.
                let delay = inner.backoff_entry.get_time_until_release();
                let weak = Rc::downgrade(this);
                let id = inner.queue.post_delayed(delay, move || {
                    if let Some(this) = weak.upgrade() {
                        this.borrow_mut().retry_timer = None;
                        work_now_internal(&this);
                    }
                });
                // `OneShotTimer::Start` stops a timer that is already running.
                if let Some(previous) = inner.retry_timer.replace(id) {
                    inner.queue.cancel(previous);
                }
            }
        }
        State::Pending => rerun_work(this, item),
        State::Idle => debug_assert!(false, "OnFollowupWorkFinished while idle"),
    }
}

/// `RerunWork()`. `WorkNow()` was called while working, so the work runs again
/// at once with the same item, to give an up-to-date result.
fn rerun_work(this: &Rc<RefCell<Inner>>, item: Box<dyn WorkItem>) {
    this.borrow_mut().state = State::Working;
    post_do_work(this, item);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The back-off policy of the C++ tests, `kTestBackoffPolicy`.
    static TEST_BACKOFF_POLICY: Policy = Policy {
        num_errors_to_ignore: 0,
        initial_delay_ms: 100,
        multiply_factor: 2.0,
        jitter_factor: 0.0,
        maximum_backoff_ms: 1000,
        entry_lifetime_ms: -1,
        always_use_initial_delay: false,
    };
    const MAX_RETRIES: i32 = 3;

    /// The follow-up that is waiting for `CompleteFollowup`.
    type PendingFollowup = (Box<dyn WorkItem>, Box<dyn FnOnce(Box<dyn WorkItem>)>);

    /// The state that the C++ test fixture keeps.
    struct Shared {
        input_value: Cell<i32>,
        output_value: Cell<i32>,
        num_work_calls_observed: Cell<i32>,
        work_finished_calls: Cell<i32>,
        on_work_finished_should_report_success: Cell<bool>,
        followup_immediately: Cell<bool>,
        followup: RefCell<Option<PendingFollowup>>,
        /// Runs inside `DoWork`, for the tests that act while work is running.
        on_work: RefCell<Option<Box<dyn Fn()>>>,
    }

    impl Shared {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                input_value: Cell::new(0),
                output_value: Cell::new(-1),
                num_work_calls_observed: Cell::new(0),
                work_finished_calls: Cell::new(0),
                on_work_finished_should_report_success: Cell::new(true),
                followup_immediately: Cell::new(true),
                followup: RefCell::new(None),
                on_work: RefCell::new(None),
            })
        }
    }

    struct TestWorkItem {
        shared: Rc<Shared>,
    }

    impl WorkItem for TestWorkItem {
        fn do_work(&mut self) {
            self.shared.output_value.set(self.shared.input_value.get());
            self.shared
                .num_work_calls_observed
                .set(self.shared.num_work_calls_observed.get() + 1);
            if let Some(on_work) = self.shared.on_work.borrow().as_ref() {
                on_work();
            }
        }

        fn followup_work(self: Box<Self>, closure: Box<dyn FnOnce(Box<dyn WorkItem>)>) {
            if self.shared.followup_immediately.get() {
                closure(self);
            } else {
                let shared = Rc::clone(&self.shared);
                *shared.followup.borrow_mut() = Some((self, closure));
            }
        }
    }

    struct TestHooks {
        shared: Rc<Shared>,
    }

    impl SerialWorkerHooks for TestHooks {
        fn create_work_item(&self) -> Box<dyn WorkItem> {
            Box::new(TestWorkItem {
                shared: Rc::clone(&self.shared),
            })
        }

        fn on_work_finished(&self, _work_item: Box<dyn WorkItem>) -> bool {
            assert_eq!(
                self.shared.output_value.get(),
                self.shared.input_value.get()
            );
            self.shared
                .work_finished_calls
                .set(self.shared.work_finished_calls.get() + 1);
            self.shared.on_work_finished_should_report_success.get()
        }
    }

    /// The origin queue. It lives for the whole test, because the worker needs a
    /// `'static` queue.
    fn new_queue() -> &'static TaskQueue {
        Box::leak(Box::new(TaskQueue::default()))
    }

    fn new_worker(
        shared: &Rc<Shared>,
        queue: &'static TaskQueue,
        policy: &'static Policy,
    ) -> SerialWorker {
        SerialWorker::new(
            queue,
            Rc::new(QueueThreadPool::new(queue)),
            Rc::new(TestHooks {
                shared: Rc::clone(shared),
            }),
            MAX_RETRIES,
            Some(policy),
        )
    }

    /// `CompleteFollowup()`: posts the stored follow-up to the origin queue.
    fn complete_followup(shared: &Shared, queue: &'static TaskQueue) {
        let (item, closure) = shared
            .followup
            .borrow_mut()
            .take()
            .expect("a follow-up is waiting");
        queue.post(move || closure(item));
    }

    #[test]
    fn run_work_multiple_times() {
        let queue = new_queue();
        let shared = Shared::new();
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        for i in 0..3 {
            shared.input_value.set(shared.input_value.get() + 1);
            worker.work_now();
            queue.run_until_idle();
            assert_eq!(shared.work_finished_calls.get(), i + 1);
        }
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn trigger_two_times_before_run() {
        let queue = new_queue();
        let shared = Shared::new();
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        shared.input_value.set(shared.input_value.get() + 1);
        worker.work_now();
        // The work is running, so this induces a second run of the work.
        worker.work_now();
        queue.run_until_idle();
        // Two cycles through the work.
        assert_eq!(shared.num_work_calls_observed.get(), 2);
        assert_eq!(shared.work_finished_calls.get(), 1);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn trigger_three_times_before_run() {
        let queue = new_queue();
        let shared = Shared::new();
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        shared.input_value.set(shared.input_value.get() + 1);
        worker.work_now();
        worker.work_now();
        // A repeat while the work is already scheduled does nothing.
        worker.work_now();
        queue.run_until_idle();
        assert_eq!(shared.num_work_calls_observed.get(), 2);
        assert_eq!(shared.work_finished_calls.get(), 1);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn retrigger_during_run() {
        let queue = new_queue();
        let shared = Shared::new();
        let worker = Rc::new(new_worker(&shared, queue, &TEST_BACKOFF_POLICY));
        let worker_for_work = Rc::clone(&worker);
        let retriggered = Cell::new(false);
        // The work is retriggered while it runs, once.
        *shared.on_work.borrow_mut() = Some(Box::new(move || {
            if !retriggered.replace(true) {
                worker_for_work.work_now();
                worker_for_work.work_now();
            }
        }));
        worker.work_now();
        queue.run_until_idle();
        // Expect a second work cycle after the first one completes.
        assert_eq!(shared.num_work_calls_observed.get(), 2);
        assert_eq!(shared.work_finished_calls.get(), 1);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn delay_followup_completion() {
        let queue = new_queue();
        let shared = Shared::new();
        shared.followup_immediately.set(false);
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        worker.work_now();
        queue.run_until_idle();
        assert_eq!(shared.work_finished_calls.get(), 0);
        complete_followup(&shared, queue);
        queue.run_until_idle();
        assert_eq!(shared.work_finished_calls.get(), 1);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn retrigger_during_followup() {
        let queue = new_queue();
        let shared = Shared::new();
        shared.followup_immediately.set(false);
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        worker.work_now();
        queue.run_until_idle();
        // The follow-up is waiting, and the worker is still working.
        worker.work_now();
        worker.work_now();
        // Expect a second work cycle after the follow-up completes.
        complete_followup(&shared, queue);
        queue.run_until_idle();
        assert_eq!(shared.num_work_calls_observed.get(), 2);
        complete_followup(&shared, queue);
        queue.run_until_idle();
        assert_eq!(shared.work_finished_calls.get(), 1);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn cancel_during_followup() {
        let queue = new_queue();
        let shared = Shared::new();
        shared.followup_immediately.set(false);
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        worker.work_now();
        queue.run_until_idle();
        worker.cancel();
        complete_followup(&shared, queue);
        queue.run_until_idle();
        assert_eq!(shared.work_finished_calls.get(), 0);
        assert!(worker.is_cancelled());
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn cancel_during_work() {
        let queue = new_queue();
        let shared = Shared::new();
        let worker = Rc::new(new_worker(&shared, queue, &TEST_BACKOFF_POLICY));
        let worker_for_work = Rc::clone(&worker);
        *shared.on_work.borrow_mut() = Some(Box::new(move || worker_for_work.cancel()));
        worker.work_now();
        queue.run_until_idle();
        // The work ran, and its result is dropped.
        assert_eq!(shared.num_work_calls_observed.get(), 1);
        assert_eq!(shared.work_finished_calls.get(), 0);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn delete_during_work() {
        let queue = new_queue();
        let shared = Shared::new();
        let slot: Rc<RefCell<Option<SerialWorker>>> = Rc::new(RefCell::new(Some(new_worker(
            &shared,
            queue,
            &TEST_BACKOFF_POLICY,
        ))));
        let slot_for_work = Rc::clone(&slot);
        *shared.on_work.borrow_mut() = Some(Box::new(move || {
            // Dropping the worker while its work runs must not panic.
            drop(slot_for_work.borrow_mut().take());
        }));
        slot.borrow().as_ref().expect("worker").work_now();
        queue.run_until_idle();
        assert_eq!(shared.num_work_calls_observed.get(), 1);
        assert_eq!(shared.work_finished_calls.get(), 0);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn delete_during_followup() {
        let queue = new_queue();
        let shared = Shared::new();
        shared.followup_immediately.set(false);
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        worker.work_now();
        queue.run_until_idle();
        drop(worker);
        complete_followup(&shared, queue);
        queue.run_until_idle();
        assert_eq!(shared.work_finished_calls.get(), 0);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn retry_and_then_succeed() {
        let queue = new_queue();
        let shared = Shared::new();
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        assert_eq!(worker.failure_count(), 0);
        // Induce a failure.
        shared.on_work_finished_should_report_success.set(false);
        shared.input_value.set(shared.input_value.get() + 1);
        worker.work_now();
        queue.run_until_idle();
        // It failed, and a retry was scheduled.
        assert_eq!(worker.failure_count(), 1);
        assert_eq!(worker.time_until_release(), TimeDelta::from_millis(100));
        // Make the next attempt succeed.
        shared.on_work_finished_should_report_success.set(true);
        queue.fast_forward_by(TimeDelta::from_millis(100));
        queue.run_until_idle();
        assert_eq!(worker.failure_count(), 0);
        assert_eq!(shared.num_work_calls_observed.get(), 2);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn external_work_request_resets_retry_state() {
        let queue = new_queue();
        let shared = Shared::new();
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        assert_eq!(worker.failure_count(), 0);
        // Induce a failure.
        shared.on_work_finished_should_report_success.set(false);
        shared.input_value.set(shared.input_value.get() + 1);
        worker.work_now();
        queue.run_until_idle();
        // It failed, and a retry was scheduled.
        assert_eq!(worker.failure_count(), 1);
        assert!(worker.retry_timer_is_running());
        assert_eq!(worker.time_until_release(), TimeDelta::from_millis(100));
        shared.on_work_finished_should_report_success.set(true);
        // The retry state is reset before the work finishes.
        worker.work_now();
        assert_eq!(worker.failure_count(), 0);
        assert!(!worker.retry_timer_is_running());
        assert_eq!(worker.time_until_release(), TimeDelta::ZERO);
        queue.run_until_idle();
        assert_eq!(shared.work_finished_calls.get(), 2);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn multiple_failure_exponential_backoff() {
        let queue = new_queue();
        let shared = Shared::new();
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        assert_eq!(worker.failure_count(), 0);
        // Induce a failure.
        shared.on_work_finished_should_report_success.set(false);
        shared.input_value.set(shared.input_value.get() + 1);
        worker.work_now();
        queue.run_until_idle();
        for attempt in 1..=MAX_RETRIES {
            // It failed, and a retry was scheduled.
            assert_eq!(worker.failure_count(), attempt);
            assert!(worker.retry_timer_is_running());
            let expected_delay = if attempt == 1 {
                100
            } else {
                100 * 2 * i64::from(attempt - 1)
            };
            assert_eq!(
                worker.time_until_release(),
                TimeDelta::from_millis(expected_delay),
                "attempt {attempt}"
            );
            // The next retry fails too.
            queue.fast_forward_by(TimeDelta::from_millis(expected_delay));
            queue.run_until_idle();
        }
        // The last retry resets the retry state.
        assert_eq!(worker.failure_count(), 0);
        assert!(!worker.retry_timer_is_running());
        assert_eq!(worker.time_until_release(), TimeDelta::ZERO);
        assert_eq!(queue.pending_count(), 0);
    }

    // The C++ destructor destroys the retry timer, so the retry never runs.
    #[test]
    fn retry_timer_is_cancelled_when_dropped() {
        let queue = new_queue();
        let shared = Shared::new();
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        shared.on_work_finished_should_report_success.set(false);
        worker.work_now();
        queue.run_until_idle();
        assert!(worker.retry_timer_is_running());
        assert_eq!(queue.pending_count(), 1);

        drop(worker);
        assert_eq!(queue.pending_count(), 0);
        queue.fast_forward_by(TimeDelta::from_millis(100));
        queue.run_until_idle();
        assert_eq!(shared.num_work_calls_observed.get(), 1);
    }

    #[test]
    fn weak_pointer_is_alive_only_while_worker_exists() {
        let queue = new_queue();
        let shared = Shared::new();
        let worker = new_worker(&shared, queue, &TEST_BACKOFF_POLICY);
        let weak = worker.as_weak_ptr();
        assert!(weak.upgrade().is_some());
        drop(worker);
        assert!(weak.upgrade().is_none());
    }
}
