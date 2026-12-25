// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webrtc/thread_wrapper.{h,cc}`: a `webrtc::Thread`
//! that runs its tasks on a single-thread task runner.
//!
//! The C++ class derives from `webrtc::Thread`, and from
//! `base::CurrentThread::DestructionObserver`. Neither exists here. The
//! `webrtc::Thread` base is the [`WebrtcThreadBase`] trait, which the caller
//! supplies. The task runner, the clock, the metronome tick snapping and the
//! coalesced tasks are traits too. The wrapper is shared with `Rc`, because
//! the tasks it posts hold weak references to it.
//!
//! The "current" wrapper is per thread, as the C++ `thread_local` is.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// How long to wait between two latency samples.
const TASK_LATENCY_SAMPLE_DURATION: TimeDelta = TimeDelta::from_secs(3);

/// `base::SingleThreadTaskRunner`. Tasks are boxed closures.
pub trait SingleThreadTaskRunner {
    /// `PostTask()`.
    fn post_task(&self, task: Box<dyn FnOnce()>);
    /// `PostDelayedTask()`: runs after `delay` from now.
    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>);
    /// `PostDelayedTaskAt()` with a precise delay: runs at `target_time`.
    fn post_delayed_task_at(&self, target_time: TimeTicks, task: Box<dyn FnOnce()>);
    /// `BelongsToCurrentThread()`.
    fn belongs_to_current_thread(&self) -> bool;
}

/// `blink::CoalescedTasks`: holds low precision tasks until the next tick.
pub trait CoalescedTasks {
    /// `QueueDelayedTask()`. Returns true when a wake-up must be posted for
    /// `snapped_target_time`.
    fn queue_delayed_task(
        &self,
        target_time: TimeTicks,
        task: Box<dyn FnOnce()>,
        snapped_target_time: TimeTicks,
    ) -> bool;
    /// `RunScheduledTasks()`. `prepare` is called before each task and
    /// `finalize` after it, with the value that `prepare` returned.
    fn run_scheduled_tasks(
        &self,
        scheduled_time: TimeTicks,
        prepare: &dyn Fn() -> Option<TimeTicks>,
        finalize: &dyn Fn(Option<TimeTicks>),
    );
    /// `Clear()`.
    fn clear(&self);
}

/// `blink::TimerBasedTickProvider::TimeSnappedToNextTick()` with its
/// default period.
pub trait TickProvider {
    fn time_snapped_to_next_tick(&self, time: TimeTicks) -> TimeTicks;
}

/// `webrtc::SocketServer`. The caller supplies it.
pub trait SocketServer {}

/// The `webrtc::Thread` base class of [`ThreadWrapper`]: the thread manager,
/// the socket server and the calls between threads. The caller supplies it.
pub trait WebrtcThreadBase {
    /// `Thread::socketserver()`.
    fn socket_server(&self) -> &dyn SocketServer;
    /// `Thread::BlockingCallImpl()`: runs `functor` on this thread and waits.
    fn blocking_call_impl(&self, functor: &mut dyn FnMut());
    /// Registers the wrapper with the thread manager and makes it the
    /// current thread. This is `ThreadManager::Add()` with
    /// `SafeWrapCurrent()`.
    fn register_wrapper(&self);
    /// Undoes [`WebrtcThreadBase::register_wrapper`]. This is
    /// `UnwrapCurrent()`, `ThreadManager::SetCurrentThread(nullptr)` and
    /// `ThreadManager::Remove()`.
    fn unregister_wrapper(&self);
}

/// Everything a [`ThreadWrapper`] needs from its environment.
pub struct ThreadWrapperDeps {
    pub base: Box<dyn WebrtcThreadBase>,
    pub task_runner: Rc<dyn SingleThreadTaskRunner>,
    pub clock: Rc<dyn Clock>,
    pub tick_provider: Rc<dyn TickProvider>,
    pub coalesced_tasks: Box<dyn CoalescedTasks>,
}

/// A callback that gets a duration sample (`SampledDurationCallback`).
pub type SampledDurationCallback = Rc<dyn Fn(TimeDelta)>;

thread_local! {
    /// `jingle_thread_wrapper`: the wrapper of this thread, if any.
    static CURRENT: RefCell<Weak<ThreadWrapper>> = const { RefCell::new(Weak::new()) };
    /// The wrapper that `EnsureForCurrentMessageLoop()` made. It is dropped
    /// when the message loop is destroyed.
    static OWNED: RefCell<Option<Rc<ThreadWrapper>>> = const { RefCell::new(None) };
}

/// `PostTaskLatencySampler`: samples the latency of tasks every few seconds.
struct PostTaskLatencySampler {
    task_runner: Rc<dyn SingleThreadTaskRunner>,
    clock: Rc<dyn Clock>,
    task_latency_callback: SampledDurationCallback,
    should_sample_next_task_duration: Cell<bool>,
}

impl PostTaskLatencySampler {
    fn new(
        task_runner: Rc<dyn SingleThreadTaskRunner>,
        clock: Rc<dyn Clock>,
        task_latency_callback: SampledDurationCallback,
    ) -> Rc<Self> {
        let sampler = Rc::new(Self {
            task_runner,
            clock,
            task_latency_callback,
            should_sample_next_task_duration: Cell::new(false),
        });
        sampler.schedule_delayed_sample();
        sampler
    }

    /// Returns whether the next task duration should be sampled, and clears
    /// the flag.
    fn should_sample_next_task_duration(&self) -> bool {
        self.should_sample_next_task_duration.replace(false)
    }

    fn schedule_delayed_sample(self: &Rc<Self>) {
        // The posted task holds a weak reference, so a dropped sampler does
        // nothing. The C++ code uses `Unretained(this)` for the same purpose.
        let weak = Rc::downgrade(self);
        self.task_runner.post_delayed_task(
            TASK_LATENCY_SAMPLE_DURATION,
            Box::new(move || {
                if let Some(sampler) = weak.upgrade() {
                    sampler.take_sample();
                }
            }),
        );
    }

    fn take_sample(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let post_timestamp = self.clock.now_ticks();
        self.task_runner.post_task(Box::new(move || {
            if let Some(sampler) = weak.upgrade() {
                sampler.finish_sample(post_timestamp);
            }
        }));
    }

    fn finish_sample(self: &Rc<Self>, post_timestamp: TimeTicks) {
        let latency = self.clock.now_ticks() - post_timestamp;
        (self.task_latency_callback)(latency);
        self.schedule_delayed_sample();
        self.should_sample_next_task_duration.set(true);
    }
}

/// `ThreadWrapper`: implements the `webrtc::Thread` interface on top of a
/// single-thread task runner. Only what P2P uses is implemented.
///
/// Create one with [`ThreadWrapper::ensure_for_current_message_loop`] or
/// [`ThreadWrapper::wrap_task_runner`].
pub struct ThreadWrapper {
    base: Box<dyn WebrtcThreadBase>,
    /// The task runner that runs the messages posted to this thread.
    task_runner: Rc<dyn SingleThreadTaskRunner>,
    clock: Rc<dyn Clock>,
    tick_provider: Rc<dyn TickProvider>,
    send_allowed: Cell<bool>,
    latency_sampler: RefCell<Option<Rc<PostTaskLatencySampler>>>,
    task_latency_callback: RefCell<Option<SampledDurationCallback>>,
    task_duration_callback: RefCell<Option<SampledDurationCallback>>,
    /// Low precision tasks are coalesced onto metronome ticks.
    coalesced_tasks: Box<dyn CoalescedTasks>,
}

impl ThreadWrapper {
    /// `EnsureForCurrentMessageLoop()`: creates the wrapper for this thread,
    /// if there is none. The wrapper is dropped by
    /// [`ThreadWrapper::will_destroy_current_message_loop`].
    pub fn ensure_for_current_message_loop(deps: ThreadWrapperDeps) {
        if Self::current().is_none() {
            let wrapper = Self::wrap_task_runner(deps);
            OWNED.with(|owned| *owned.borrow_mut() = Some(wrapper));
        }
    }

    /// `WrapTaskRunner()`: creates a wrapper that runs tasks on
    /// `deps.task_runner`, which must belong to this thread. The C++ code
    /// returns a `unique_ptr`. Here the wrapper is an `Rc`, because the tasks
    /// hold weak references to it.
    pub fn wrap_task_runner(deps: ThreadWrapperDeps) -> Rc<Self> {
        debug_assert!(deps.task_runner.belongs_to_current_thread());
        debug_assert!(Self::current().is_none());
        let wrapper = Rc::new(Self {
            base: deps.base,
            task_runner: deps.task_runner,
            clock: deps.clock,
            tick_provider: deps.tick_provider,
            send_allowed: Cell::new(false),
            latency_sampler: RefCell::new(None),
            task_latency_callback: RefCell::new(None),
            task_duration_callback: RefCell::new(None),
            coalesced_tasks: deps.coalesced_tasks,
        });
        CURRENT.with(|current| *current.borrow_mut() = Rc::downgrade(&wrapper));
        wrapper.base.register_wrapper();
        wrapper
    }

    /// `current()`: the wrapper of this thread, or `None`.
    pub fn current() -> Option<Rc<Self>> {
        CURRENT.with(|current| current.borrow().upgrade())
    }

    /// `WillDestroyCurrentMessageLoop()`. The C++ code deletes the wrapper
    /// here. This drops the wrapper that
    /// [`ThreadWrapper::ensure_for_current_message_loop`] made.
    pub fn will_destroy_current_message_loop() {
        let owned = OWNED.with(|owned| owned.borrow_mut().take());
        drop(owned);
    }

    /// `SetLatencyAndTaskDurationCallbacks()`. Samples are taken every few
    /// seconds, and the callbacks run in the task runner's context.
    pub fn set_latency_and_task_duration_callbacks(
        &self,
        task_latency_callback: Option<SampledDurationCallback>,
        task_duration_callback: Option<SampledDurationCallback>,
    ) {
        *self.task_latency_callback.borrow_mut() = task_latency_callback;
        *self.task_duration_callback.borrow_mut() = task_duration_callback;
    }

    /// `set_send_allowed()`.
    pub fn set_send_allowed(&self, allowed: bool) {
        self.send_allowed.set(allowed);
    }

    /// `SocketServer()`.
    pub fn socket_server(&self) -> &dyn SocketServer {
        self.base.socket_server()
    }

    /// `BlockingCallImpl()`. Only the same thread may send to this thread
    /// without `send_allowed`. The check is a debug check, as in C++.
    pub fn blocking_call_impl(&self, functor: &mut dyn FnMut()) {
        match Self::current() {
            Some(current_thread) => {
                if !std::ptr::eq(Rc::as_ptr(&current_thread), self) {
                    debug_assert!(
                        current_thread.send_allowed.get(),
                        "Send()'ing synchronous messages is not allowed from the current thread."
                    );
                }
            }
            None => debug_assert!(
                false,
                "BlockingCall() can be called only from a thread that has ThreadWrapper."
            ),
        }
        self.base.blocking_call_impl(functor);
    }

    /// `PostTaskImpl()`. The task does not run if the wrapper is gone.
    pub fn post_task_impl(self: &Rc<Self>, task: Box<dyn FnOnce()>) {
        let weak = Rc::downgrade(self);
        self.task_runner.post_task(Box::new(move || {
            if let Some(wrapper) = weak.upgrade() {
                wrapper.run_task_queue_task(task);
            }
        }));
    }

    /// `PostDelayedTaskImpl()`. A low precision task is coalesced onto the
    /// next metronome tick. A high precision task runs at its own time.
    pub fn post_delayed_task_impl(
        self: &Rc<Self>,
        task: Box<dyn FnOnce()>,
        delay: TimeDelta,
        high_precision: bool,
    ) {
        let target_time = self.clock.now_ticks() + delay;
        if high_precision {
            let weak = Rc::downgrade(self);
            self.task_runner.post_delayed_task_at(
                target_time,
                Box::new(move || {
                    if let Some(wrapper) = weak.upgrade() {
                        wrapper.run_task_queue_task(task);
                    }
                }),
            );
            return;
        }
        // Coalesce low precision tasks onto the metronome.
        let snapped_target_time = self.tick_provider.time_snapped_to_next_tick(target_time);
        if self
            .coalesced_tasks
            .queue_delayed_task(target_time, task, snapped_target_time)
        {
            let weak = Rc::downgrade(self);
            self.task_runner.post_delayed_task_at(
                snapped_target_time,
                Box::new(move || {
                    if let Some(wrapper) = weak.upgrade() {
                        wrapper.run_coalesced_task_queue_tasks(snapped_target_time);
                    }
                }),
            );
        }
    }

    /// `PrepareRunTask()`. Returns the start time of the task when its
    /// duration is to be sampled.
    fn prepare_run_task(self: &Rc<Self>) -> Option<TimeTicks> {
        if self.latency_sampler.borrow().is_none() {
            let callback = self.task_latency_callback.borrow_mut().take();
            if let Some(callback) = callback {
                let sampler = PostTaskLatencySampler::new(
                    Rc::clone(&self.task_runner),
                    Rc::clone(&self.clock),
                    callback,
                );
                *self.latency_sampler.borrow_mut() = Some(sampler);
            }
        }
        let duration_callback_set = self.task_duration_callback.borrow().is_some();
        let sampler = self.latency_sampler.borrow().clone();
        match sampler {
            Some(sampler)
                if duration_callback_set && sampler.should_sample_next_task_duration() =>
            {
                Some(self.clock.now_ticks())
            }
            _ => None,
        }
    }

    /// `RunTaskQueueTask()`.
    fn run_task_queue_task(self: &Rc<Self>, task: Box<dyn FnOnce()>) {
        let task_start_timestamp = self.prepare_run_task();
        task();
        self.finalize_run_task(task_start_timestamp);
    }

    /// `RunCoalescedTaskQueueTasks()`.
    fn run_coalesced_task_queue_tasks(self: &Rc<Self>, scheduled_time: TimeTicks) {
        let prepare = || self.prepare_run_task();
        let finalize = |start: Option<TimeTicks>| self.finalize_run_task(start);
        self.coalesced_tasks
            .run_scheduled_tasks(scheduled_time, &prepare, &finalize);
    }

    /// `FinalizeRunTask()`. Reports the duration of a sampled task.
    fn finalize_run_task(&self, task_start_timestamp: Option<TimeTicks>) {
        if let Some(start) = task_start_timestamp {
            let callback = self.task_duration_callback.borrow().clone();
            if let Some(callback) = callback {
                callback(self.clock.now_ticks() - start);
            }
        }
    }

    /// `ThreadWrapper::Quit()`. The C++ override only says `NOTREACHED()`:
    /// the wrapper runs on a message loop that it does not own, so nothing
    /// calls this. The port does nothing.
    pub fn quit(&self) {}

    /// `ThreadWrapper::Restart()`. The C++ override only says `NOTREACHED()`.
    /// The port does nothing.
    pub fn restart(&self) {}

    /// `ThreadWrapper::GetDelay()`. The C++ override only says `NOTREACHED()`
    /// and has no return value. The port returns [`NotReached`] instead of a
    /// made-up delay.
    pub fn get_delay(&self) -> Result<i32, NotReached> {
        Err(NotReached)
    }

    /// `ThreadWrapper::Stop()`. The C++ override only says `NOTREACHED()`.
    /// The port does nothing.
    pub fn stop(&self) {}

    /// `ThreadWrapper::Run()`. The C++ override only says `NOTREACHED()`.
    /// The port does nothing.
    pub fn run(&self) {}
}

/// Returned by [`ThreadWrapper::get_delay`], the one C++ override with a
/// return value, whose C++ body is only `NOTREACHED()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotReached;

impl Drop for ThreadWrapper {
    fn drop(&mut self) {
        self.base.unregister_wrapper();
        self.coalesced_tasks.clear();
        // The thread-local pointer is cleared last, as `resetter_` does.
        CURRENT.with(|current| *current.borrow_mut() = Weak::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;

    /// A task runner over a `TaskQueue`, which also serves as the clock.
    struct QueueRunner(TaskQueue);

    impl SingleThreadTaskRunner for QueueRunner {
        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.0.post(task);
        }
        fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
            self.0.post_delayed(delay, task);
        }
        fn post_delayed_task_at(&self, target_time: TimeTicks, task: Box<dyn FnOnce()>) {
            let now = self.0.now_ticks();
            self.0.post_delayed(target_time - now, task);
        }
        fn belongs_to_current_thread(&self) -> bool {
            true
        }
    }

    struct NoSocketServer;
    impl SocketServer for NoSocketServer {}

    /// Runs the blocking call directly, as on the same thread.
    struct SameThreadBase;
    impl WebrtcThreadBase for SameThreadBase {
        fn socket_server(&self) -> &dyn SocketServer {
            &NoSocketServer
        }
        fn blocking_call_impl(&self, functor: &mut dyn FnMut()) {
            functor();
        }
        fn register_wrapper(&self) {}
        fn unregister_wrapper(&self) {}
    }

    struct IdentityTicks;
    impl TickProvider for IdentityTicks {
        fn time_snapped_to_next_tick(&self, time: TimeTicks) -> TimeTicks {
            time
        }
    }

    /// A task with its target time.
    type PendingTask = (TimeTicks, Box<dyn FnOnce()>);

    /// Holds the low precision tasks until they are scheduled.
    #[derive(Default)]
    struct SimpleCoalescing {
        tasks: RefCell<Vec<PendingTask>>,
    }
    impl CoalescedTasks for SimpleCoalescing {
        fn queue_delayed_task(
            &self,
            target_time: TimeTicks,
            task: Box<dyn FnOnce()>,
            _snapped_target_time: TimeTicks,
        ) -> bool {
            self.tasks.borrow_mut().push((target_time, task));
            true
        }
        fn run_scheduled_tasks(
            &self,
            scheduled_time: TimeTicks,
            prepare: &dyn Fn() -> Option<TimeTicks>,
            finalize: &dyn Fn(Option<TimeTicks>),
        ) {
            let all = std::mem::take(&mut *self.tasks.borrow_mut());
            let (due, later): (Vec<_>, Vec<_>) = all
                .into_iter()
                .partition(|(target, _)| *target <= scheduled_time);
            *self.tasks.borrow_mut() = later;
            for (_, task) in due {
                let start = prepare();
                task();
                finalize(start);
            }
        }
        fn clear(&self) {
            self.tasks.borrow_mut().clear();
        }
    }

    fn deps(queue: &TaskQueue) -> ThreadWrapperDeps {
        ThreadWrapperDeps {
            base: Box::new(SameThreadBase),
            task_runner: Rc::new(QueueRunner(queue.clone())),
            clock: Rc::new(queue.clone()),
            tick_provider: Rc::new(IdentityTicks),
            coalesced_tasks: Box::new(SimpleCoalescing::default()),
        }
    }

    #[test]
    fn ensure_for_current_message_loop_creates_one_wrapper() {
        let queue = TaskQueue::default();
        ThreadWrapper::ensure_for_current_message_loop(deps(&queue));
        let first = ThreadWrapper::current().expect("wrapper exists");
        ThreadWrapper::ensure_for_current_message_loop(deps(&queue));
        let second = ThreadWrapper::current().expect("wrapper still exists");
        assert!(Rc::ptr_eq(&first, &second));
        drop(first);
        drop(second);
        ThreadWrapper::will_destroy_current_message_loop();
        assert!(ThreadWrapper::current().is_none());
    }

    #[test]
    fn post_task_runs_in_order() {
        let queue = TaskQueue::default();
        ThreadWrapper::ensure_for_current_message_loop(deps(&queue));
        let wrapper = ThreadWrapper::current().expect("wrapper exists");
        let order = Rc::new(RefCell::new(Vec::new()));
        for i in 1..=4 {
            let order = Rc::clone(&order);
            wrapper.post_task_impl(Box::new(move || order.borrow_mut().push(i)));
        }
        queue.run_until_idle();
        assert_eq!(*order.borrow(), vec![1, 2, 3, 4]);
        drop(wrapper);
        ThreadWrapper::will_destroy_current_message_loop();
    }

    #[test]
    fn high_precision_delayed_tasks_run_at_their_delay() {
        let queue = TaskQueue::default();
        ThreadWrapper::ensure_for_current_message_loop(deps(&queue));
        let wrapper = ThreadWrapper::current().expect("wrapper exists");
        let order = Rc::new(RefCell::new(Vec::new()));
        for (i, millis) in [(1, 10), (2, 20), (3, 30), (4, 40)] {
            let order = Rc::clone(&order);
            wrapper.post_delayed_task_impl(
                Box::new(move || order.borrow_mut().push(i)),
                TimeDelta::from_millis(millis),
                true,
            );
        }
        queue.fast_forward_by(TimeDelta::from_millis(40));
        assert_eq!(*order.borrow(), vec![1, 2, 3, 4]);
        drop(wrapper);
        ThreadWrapper::will_destroy_current_message_loop();
    }

    #[test]
    fn blocking_call_on_same_thread_runs_the_functor() {
        let queue = TaskQueue::default();
        ThreadWrapper::ensure_for_current_message_loop(deps(&queue));
        let wrapper = ThreadWrapper::current().expect("wrapper exists");
        let mut called = 0;
        wrapper.blocking_call_impl(&mut || called += 1);
        assert_eq!(called, 1);
        drop(wrapper);
        ThreadWrapper::will_destroy_current_message_loop();
    }

    #[test]
    fn low_precision_delayed_task_runs_at_its_tick() {
        let queue = TaskQueue::default();
        ThreadWrapper::ensure_for_current_message_loop(deps(&queue));
        let wrapper = ThreadWrapper::current().expect("wrapper exists");
        let ran = Rc::new(RefCell::new(false));
        let flag = Rc::clone(&ran);
        wrapper.post_delayed_task_impl(
            Box::new(move || *flag.borrow_mut() = true),
            TimeDelta::from_millis(10),
            false,
        );
        queue.fast_forward_by(TimeDelta::from_millis(5));
        assert!(!*ran.borrow());
        queue.fast_forward_by(TimeDelta::from_millis(5));
        assert!(*ran.borrow());
        drop(wrapper);
        ThreadWrapper::will_destroy_current_message_loop();
    }

    #[test]
    fn latency_is_sampled_every_three_seconds() {
        let queue = TaskQueue::default();
        ThreadWrapper::ensure_for_current_message_loop(deps(&queue));
        let wrapper = ThreadWrapper::current().expect("wrapper exists");
        let samples = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&samples);
        wrapper.set_latency_and_task_duration_callbacks(
            Some(Rc::new(move |latency| recorded.borrow_mut().push(latency))),
            None,
        );
        // Running a task starts the sampler. The first sample comes 3 s later.
        wrapper.post_task_impl(Box::new(|| {}));
        queue.fast_forward_by(TimeDelta::from_secs(10));
        assert_eq!(samples.borrow().len(), 3);
        assert!(samples
            .borrow()
            .iter()
            .all(|latency| *latency == TimeDelta::ZERO));
        drop(wrapper);
        ThreadWrapper::will_destroy_current_message_loop();
    }

    #[test]
    fn overrides_that_are_not_reached_do_nothing() {
        let queue = TaskQueue::default();
        ThreadWrapper::ensure_for_current_message_loop(deps(&queue));
        let wrapper = ThreadWrapper::current().expect("wrapper exists");
        wrapper.quit();
        wrapper.restart();
        wrapper.stop();
        wrapper.run();
        assert_eq!(wrapper.get_delay(), Err(NotReached));
        drop(wrapper);
        ThreadWrapper::will_destroy_current_message_loop();
    }
}
