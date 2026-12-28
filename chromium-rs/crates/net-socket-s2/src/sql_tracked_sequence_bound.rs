// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_tracked_sequence_bound.h`, with its unit
//! tests from `sql_tracked_sequence_bound_unittest.cc`.
//!
//! The C++ class wraps `base::SequenceBound`, and calls `SqlAsyncTaskManager`
//! and `SqlAsyncTaskToken`. None of these is in a crate. The calls that the
//! wrapper makes on them are the traits [`SequencedTaskRunner`],
//! [`SqlAsyncTaskManager`] and [`SqlAsyncTaskToken`]. [`SequenceBound`] is the
//! part of `base::SequenceBound` that the wrapper uses.
//!
//! The object lives on the sequence of the task runner. Its methods run there
//! and their replies run on the caller's sequence, in
//! [`SqlAsyncTaskManager::run_until_all_tasks_complete_for_test`]. The manager
//! is shared (`Arc`), not borrowed as in the C++.

use std::any::TypeId;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// `base::SequencedTaskRunner`, the part that the wrapper uses. It runs tasks
/// one after another, in the order they were posted.
pub trait SequencedTaskRunner: Send + Sync {
    /// Posts `task`. It runs later, on the sequence.
    fn post_task(&self, task: Box<dyn FnOnce() + Send>);
}

/// `SqlAsyncTaskToken`: a task stays pending while its token is alive.
pub trait SqlAsyncTaskToken: Send {}

/// The calls that the wrapper makes on `SqlAsyncTaskManager`.
pub trait SqlAsyncTaskManager: Send + Sync {
    /// `StartTask()`: returns a token. The manager counts the task as pending
    /// until the token is dropped.
    fn start_task(&self) -> Box<dyn SqlAsyncTaskToken>;

    /// Hands `reply` to the sequence of the manager. It runs in
    /// [`SqlAsyncTaskManager::run_until_all_tasks_complete_for_test`]. This is
    /// the reply of `PostTaskAndReply`.
    fn post_reply(&self, reply: Box<dyn FnOnce() + Send>);

    /// `RunUntilAllTasksCompleteForTest()`: runs the replies until no task is
    /// pending.
    fn run_until_all_tasks_complete_for_test(&self);
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type Slot<T> = Arc<Mutex<Option<T>>>;

/// The part of `base::SequenceBound<T>` that the wrapper uses. `T` is built on
/// the sequence, and is destroyed there by [`SequenceBound::reset`].
pub struct SequenceBound<T: Send + 'static> {
    runner: Option<Arc<dyn SequencedTaskRunner>>,
    slot: Slot<T>,
}

impl<T: Send + 'static> SequenceBound<T> {
    /// `base::SequenceBound()`: a null bound.
    pub fn null() -> Self {
        SequenceBound {
            runner: None,
            slot: Arc::new(Mutex::new(None)),
        }
    }

    /// `base::SequenceBound(task_runner, args...)`: `construct` builds the
    /// object on the sequence.
    pub fn new(
        runner: Arc<dyn SequencedTaskRunner>,
        construct: impl FnOnce() -> T + Send + 'static,
    ) -> Self {
        let slot: Slot<T> = Arc::new(Mutex::new(None));
        let target = Arc::clone(&slot);
        runner.post_task(Box::new(move || {
            *lock(&target) = Some(construct());
        }));
        SequenceBound {
            runner: Some(runner),
            slot,
        }
    }

    /// Returns true if the bound holds no object.
    pub fn is_null(&self) -> bool {
        self.runner.is_none()
    }

    /// Destroys the object on its sequence, and makes the bound null.
    pub fn reset(&mut self) {
        if let Some(runner) = self.runner.take() {
            let target = Arc::clone(&self.slot);
            runner.post_task(Box::new(move || {
                *lock(&target) = None;
            }));
        }
    }
}

impl<T: Send + 'static> Drop for SequenceBound<T> {
    fn drop(&mut self) {
        self.reset();
    }
}

/// A callback of [`CallProxy::then`]. A method that returns `()` takes a
/// callback with no argument, and any other method takes one argument, the
/// result. The marker tells the two impls apart.
pub trait ThenCallback<R, Marker>: Send + 'static {
    /// Turns the callback into the function that gets the result.
    fn into_reply(self) -> Box<dyn FnOnce(R) + Send>;
}

/// Marker of a callback for a method that returns `()`.
pub struct VoidThen;

/// Marker of a callback for a method that returns a value.
pub struct ValueThen;

impl<F: FnOnce() + Send + 'static> ThenCallback<(), VoidThen> for F {
    fn into_reply(self) -> Box<dyn FnOnce(()) + Send> {
        Box::new(move |()| self())
    }
}

impl<R: 'static, F: FnOnce(R) + Send + 'static> ThenCallback<R, ValueThen> for F {
    fn into_reply(self) -> Box<dyn FnOnce(R) + Send> {
        Box::new(self)
    }
}

type Method<T, R, A> = Box<dyn FnOnce(&mut T, A) -> R + Send>;

/// `SqlTrackedSequenceBound::CallProxy`: collects the arguments of one call,
/// and runs it when [`CallProxy::then`] is called, or when the proxy is dropped
/// for a method that returns `()`.
///
/// # Panics
///
/// Dropping the proxy of a method that returns a value, without calling
/// `then`, panics. So does running a method that takes arguments without
/// [`CallProxy::with_args`].
pub struct CallProxy<T, R, A>
where
    T: Send + 'static,
    R: Send + 'static,
    A: Send + 'static,
{
    runner: Arc<dyn SequencedTaskRunner>,
    slot: Slot<T>,
    manager: Arc<dyn SqlAsyncTaskManager>,
    method: Option<Method<T, R, A>>,
    args: Option<A>,
    token: Option<Box<dyn SqlAsyncTaskToken>>,
}

impl<T, R, A> CallProxy<T, R, A>
where
    T: Send + 'static,
    R: Send + 'static,
    A: Send + 'static,
{
    /// Gives the argument of a method that takes one. A method that takes
    /// several arguments takes them as a tuple.
    pub fn with_args(mut self, args: A) -> Self {
        self.args = Some(args);
        self
    }

    /// Runs the call. `callback` runs on the caller's sequence, with the result
    /// of the method, and then the task ends.
    pub fn then<M, C: ThenCallback<R, M>>(mut self, callback: C) {
        self.execute(callback.into_reply());
    }

    fn execute(&mut self, then: Box<dyn FnOnce(R) + Send>) {
        let Some(token) = self.token.take() else {
            return;
        };
        let Some(method) = self.method.take() else {
            return;
        };
        let Some(args) = self.args.take() else {
            panic!("Wrong number of arguments provided to WithArgs(). Expected 1, got 0.");
        };
        let slot = Arc::clone(&self.slot);
        let manager = Arc::clone(&self.manager);
        self.runner.post_task(Box::new(move || {
            let result = {
                let mut guard = lock(&slot);
                let Some(object) = guard.as_mut() else {
                    panic!("AsyncCall() on a SequenceBound that was reset");
                };
                method(object, args)
            };
            // The token is dropped with the reply, after the callback ran, so
            // the task stays pending until then.
            manager.post_reply(Box::new(move || {
                then(result);
                drop(token);
            }));
        }));
    }
}

impl<T, R, A> Drop for CallProxy<T, R, A>
where
    T: Send + 'static,
    R: Send + 'static,
    A: Send + 'static,
{
    fn drop(&mut self) {
        if self.token.is_none() {
            return;
        }
        if TypeId::of::<R>() == TypeId::of::<()>() {
            self.execute(Box::new(|_: R| {}));
        } else {
            panic!("Then() not invoked for a method that returns a non-void type");
        }
    }
}

/// `net/disk_cache/sql/sql_tracked_sequence_bound.h`: a [`SequenceBound`] whose
/// calls are tracked by a [`SqlAsyncTaskManager`]. Each call and each
/// destruction keeps a task pending until it has finished on the caller's
/// sequence.
pub struct SqlTrackedSequenceBound<T: Send + 'static> {
    task_runner: Option<Arc<dyn SequencedTaskRunner>>,
    async_task_manager: Option<Arc<dyn SqlAsyncTaskManager>>,
    sequence_bound: SequenceBound<T>,
}

impl<T: Send + 'static> Default for SqlTrackedSequenceBound<T> {
    /// A null bound, with no task runner and no manager.
    fn default() -> Self {
        SqlTrackedSequenceBound {
            task_runner: None,
            async_task_manager: None,
            sequence_bound: SequenceBound::null(),
        }
    }
}

impl<T: Send + 'static> SqlTrackedSequenceBound<T> {
    /// Builds `T` on the sequence of `task_runner`, and tracks the build with
    /// `async_task_manager`.
    pub fn new(
        task_runner: Arc<dyn SequencedTaskRunner>,
        async_task_manager: Arc<dyn SqlAsyncTaskManager>,
        construct: impl FnOnce() -> T + Send + 'static,
    ) -> Self {
        let sequence_bound = SequenceBound::new(Arc::clone(&task_runner), construct);
        let this = SqlTrackedSequenceBound {
            task_runner: Some(task_runner),
            async_task_manager: Some(async_task_manager),
            sequence_bound,
        };
        this.post_tracking_task();
        this
    }

    /// Returns true if the bound holds no object.
    pub fn is_null(&self) -> bool {
        self.sequence_bound.is_null()
    }

    /// `explicit operator bool`: true if the bound holds an object. It is
    /// `!is_null()`.
    pub fn is_bound(&self) -> bool {
        !self.is_null()
    }

    /// Destroys the object on its sequence. The destruction is tracked.
    pub fn reset(&mut self) {
        if !self.sequence_bound.is_null() {
            self.sequence_bound.reset();
            self.post_tracking_task();
        }
    }

    /// `AsyncCall()` for a method without arguments. The call runs when the
    /// proxy is dropped, if the method returns `()`, or when `then` is called.
    ///
    /// # Panics
    ///
    /// Panics if the bound has no manager, or is null.
    pub fn async_call<R: Send + 'static>(&self, method: fn(&mut T) -> R) -> CallProxy<T, R, ()> {
        self.make_proxy(
            Box::new(move |object: &mut T, (): ()| method(object)),
            Some(()),
        )
    }

    /// `AsyncCall()` for a method with one argument. Give the argument with
    /// [`CallProxy::with_args`].
    ///
    /// # Panics
    ///
    /// Panics if the bound has no manager, or is null.
    pub fn async_call_with_args<A: Send + 'static, R: Send + 'static>(
        &self,
        method: fn(&mut T, A) -> R,
    ) -> CallProxy<T, R, A> {
        self.make_proxy(Box::new(method), None)
    }

    fn make_proxy<R: Send + 'static, A: Send + 'static>(
        &self,
        method: Method<T, R, A>,
        args: Option<A>,
    ) -> CallProxy<T, R, A> {
        let Some(manager) = self.async_task_manager.as_ref() else {
            panic!("CHECK failed: async_task_manager_");
        };
        let token = manager.start_task();
        let Some(runner) = self.sequence_bound.runner.as_ref() else {
            panic!("AsyncCall() on a null SequenceBound");
        };
        CallProxy {
            runner: Arc::clone(runner),
            slot: Arc::clone(&self.sequence_bound.slot),
            manager: Arc::clone(manager),
            method: Some(method),
            args,
            token: Some(token),
        }
    }

    /// `PostTrackingTask()`: a task that keeps one token pending until the
    /// sequence has run every task that was posted before it.
    fn post_tracking_task(&self) {
        if let (Some(manager), Some(runner)) = (&self.async_task_manager, &self.task_runner) {
            let token = manager.start_task();
            let manager = Arc::clone(manager);
            runner.post_task(Box::new(move || {
                manager.post_reply(Box::new(move || drop(token)));
            }));
        }
    }
}

impl<T: Send + 'static> Drop for SqlTrackedSequenceBound<T> {
    fn drop(&mut self) {
        self.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
    use std::sync::{mpsc, Condvar};
    use std::thread;

    /// The flags that the test backend sets. They are per test, not global.
    #[derive(Default)]
    struct Flags {
        did_construct: AtomicBool,
        did_destruct: AtomicBool,
        did_run_void_method: AtomicBool,
        did_run_void_method_with_args: AtomicBool,
        did_run_int_method: AtomicBool,
        did_run_int_method_with_args: AtomicBool,
        arg_x: AtomicI32,
    }

    struct DummyBackend {
        flags: Arc<Flags>,
    }

    impl DummyBackend {
        fn new(flags: Arc<Flags>) -> Self {
            flags.did_construct.store(true, Ordering::SeqCst);
            DummyBackend { flags }
        }

        fn void_method(&mut self) {
            self.flags.did_run_void_method.store(true, Ordering::SeqCst);
        }

        fn void_method_with_args(&mut self, x: i32) {
            self.flags
                .did_run_void_method_with_args
                .store(true, Ordering::SeqCst);
            self.flags.arg_x.store(x, Ordering::SeqCst);
        }

        fn int_method(&mut self) -> i32 {
            self.flags.did_run_int_method.store(true, Ordering::SeqCst);
            42
        }

        fn int_method_with_args(&mut self, x: i32) -> i32 {
            self.flags
                .did_run_int_method_with_args
                .store(true, Ordering::SeqCst);
            x * 2
        }
    }

    impl Drop for DummyBackend {
        fn drop(&mut self) {
            self.flags.did_destruct.store(true, Ordering::SeqCst);
        }
    }

    type Task = Box<dyn FnOnce() + Send>;

    /// A sequence: a thread that runs the posted tasks in order. It ends when
    /// the runner is dropped.
    struct ThreadRunner {
        sender: Mutex<mpsc::Sender<Task>>,
    }

    impl ThreadRunner {
        fn new() -> Arc<Self> {
            let (sender, receiver) = mpsc::channel::<Task>();
            thread::spawn(move || {
                for task in receiver {
                    task();
                }
            });
            Arc::new(ThreadRunner {
                sender: Mutex::new(sender),
            })
        }
    }

    impl SequencedTaskRunner for ThreadRunner {
        fn post_task(&self, task: Task) {
            // The thread runs until the runner is dropped, so the send works.
            let _ = lock(&self.sender).send(task);
        }
    }

    struct Inner {
        state: Mutex<State>,
        changed: Condvar,
    }

    #[derive(Default)]
    struct State {
        pending: usize,
        replies: VecDeque<Box<dyn FnOnce() + Send>>,
    }

    /// `SqlAsyncTaskManager` for the tests: it counts the pending tokens, and
    /// runs the replies on the test thread.
    struct TaskManager {
        inner: Arc<Inner>,
    }

    struct Token {
        inner: Arc<Inner>,
    }

    impl SqlAsyncTaskToken for Token {}

    impl Drop for Token {
        fn drop(&mut self) {
            lock(&self.inner.state).pending -= 1;
            self.inner.changed.notify_all();
        }
    }

    impl TaskManager {
        fn new() -> Arc<Self> {
            Arc::new(TaskManager {
                inner: Arc::new(Inner {
                    state: Mutex::new(State::default()),
                    changed: Condvar::new(),
                }),
            })
        }
    }

    impl SqlAsyncTaskManager for TaskManager {
        fn start_task(&self) -> Box<dyn SqlAsyncTaskToken> {
            lock(&self.inner.state).pending += 1;
            Box::new(Token {
                inner: Arc::clone(&self.inner),
            })
        }

        fn post_reply(&self, reply: Box<dyn FnOnce() + Send>) {
            lock(&self.inner.state).replies.push_back(reply);
            self.inner.changed.notify_all();
        }

        fn run_until_all_tasks_complete_for_test(&self) {
            loop {
                let reply = {
                    let mut state = lock(&self.inner.state);
                    loop {
                        if let Some(reply) = state.replies.pop_front() {
                            break Some(reply);
                        }
                        if state.pending == 0 {
                            break None;
                        }
                        state = self
                            .inner
                            .changed
                            .wait(state)
                            .unwrap_or_else(PoisonError::into_inner);
                    }
                };
                match reply {
                    Some(reply) => reply(),
                    None => return,
                }
            }
        }
    }

    struct Fixture {
        manager: Arc<TaskManager>,
        runner: Arc<ThreadRunner>,
        flags: Arc<Flags>,
    }

    impl Fixture {
        fn new() -> Self {
            Fixture {
                manager: TaskManager::new(),
                runner: ThreadRunner::new(),
                flags: Arc::new(Flags::default()),
            }
        }

        fn bound(&self) -> SqlTrackedSequenceBound<DummyBackend> {
            let flags = Arc::clone(&self.flags);
            SqlTrackedSequenceBound::new(
                Arc::clone(&self.runner) as Arc<dyn SequencedTaskRunner>,
                Arc::clone(&self.manager) as Arc<dyn SqlAsyncTaskManager>,
                move || DummyBackend::new(flags),
            )
        }

        fn load(flag: &AtomicBool) -> bool {
            flag.load(Ordering::SeqCst)
        }
    }

    #[test]
    fn async_call() {
        let fixture = Fixture::new();
        let tracked_sequence_bound = fixture.bound();

        tracked_sequence_bound.async_call(DummyBackend::void_method);
        fixture.manager.run_until_all_tasks_complete_for_test();
        assert!(Fixture::load(&fixture.flags.did_run_void_method));
    }

    #[test]
    fn async_call_with_args() {
        let fixture = Fixture::new();
        let tracked_sequence_bound = fixture.bound();

        tracked_sequence_bound
            .async_call_with_args(DummyBackend::void_method_with_args)
            .with_args(10);
        fixture.manager.run_until_all_tasks_complete_for_test();
        assert!(Fixture::load(&fixture.flags.did_run_void_method_with_args));
        assert_eq!(10, fixture.flags.arg_x.load(Ordering::SeqCst));
    }

    #[test]
    fn async_call_then() {
        let fixture = Fixture::new();
        let tracked_sequence_bound = fixture.bound();

        let then_called = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&then_called);
        tracked_sequence_bound
            .async_call(DummyBackend::void_method)
            .then(move || flag.store(true, Ordering::SeqCst));
        fixture.manager.run_until_all_tasks_complete_for_test();
        assert!(Fixture::load(&fixture.flags.did_run_void_method));
        assert!(Fixture::load(&then_called));
    }

    #[test]
    fn async_call_with_args_then() {
        let fixture = Fixture::new();
        let tracked_sequence_bound = fixture.bound();

        let then_called = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&then_called);
        tracked_sequence_bound
            .async_call_with_args(DummyBackend::void_method_with_args)
            .with_args(20)
            .then(move || flag.store(true, Ordering::SeqCst));
        fixture.manager.run_until_all_tasks_complete_for_test();
        assert!(Fixture::load(&fixture.flags.did_run_void_method_with_args));
        assert_eq!(20, fixture.flags.arg_x.load(Ordering::SeqCst));
        assert!(Fixture::load(&then_called));
    }

    #[test]
    #[should_panic(expected = "Then() not invoked for a method that returns a non-void type")]
    fn int_async_call() {
        let fixture = Fixture::new();
        let tracked_sequence_bound = fixture.bound();

        tracked_sequence_bound.async_call(DummyBackend::int_method);
    }

    #[test]
    fn int_async_call_then() {
        let fixture = Fixture::new();
        let tracked_sequence_bound = fixture.bound();

        let then_result = Arc::new(AtomicI32::new(0));
        let result = Arc::clone(&then_result);
        tracked_sequence_bound
            .async_call(DummyBackend::int_method)
            .then(move |value: i32| result.store(value, Ordering::SeqCst));
        fixture.manager.run_until_all_tasks_complete_for_test();
        assert!(Fixture::load(&fixture.flags.did_run_int_method));
        assert_eq!(42, then_result.load(Ordering::SeqCst));
    }

    #[test]
    fn int_async_call_with_args_then() {
        let fixture = Fixture::new();
        let tracked_sequence_bound = fixture.bound();

        let then_result = Arc::new(AtomicI32::new(0));
        let result = Arc::clone(&then_result);
        tracked_sequence_bound
            .async_call_with_args(DummyBackend::int_method_with_args)
            .with_args(5)
            .then(move |value: i32| result.store(value, Ordering::SeqCst));
        fixture.manager.run_until_all_tasks_complete_for_test();
        assert!(Fixture::load(&fixture.flags.did_run_int_method_with_args));
        assert_eq!(10, then_result.load(Ordering::SeqCst));
    }

    #[test]
    #[should_panic(expected = "Wrong number of arguments provided to WithArgs")]
    fn missing_with_args() {
        let fixture = Fixture::new();
        let tracked_sequence_bound = fixture.bound();

        tracked_sequence_bound.async_call_with_args(DummyBackend::void_method_with_args);
    }

    #[test]
    fn explicit_bool_is_true_only_while_the_bound_holds_an_object() {
        let fixture = Fixture::new();
        let mut tracked_sequence_bound = fixture.bound();
        assert!(tracked_sequence_bound.is_bound());

        tracked_sequence_bound.reset();
        assert!(!tracked_sequence_bound.is_bound());
        fixture.manager.run_until_all_tasks_complete_for_test();

        let null_bound: SqlTrackedSequenceBound<DummyBackend> = SqlTrackedSequenceBound::default();
        assert!(!null_bound.is_bound());
    }

    #[test]
    fn construction_and_destruction_tracked() {
        let fixture = Fixture::new();
        {
            let _tracked_sequence_bound = fixture.bound();
        }

        fixture.manager.run_until_all_tasks_complete_for_test();
        assert!(Fixture::load(&fixture.flags.did_construct));
        assert!(Fixture::load(&fixture.flags.did_destruct));
    }
}
