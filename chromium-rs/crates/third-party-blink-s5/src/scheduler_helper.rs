// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `platform/scheduler/common/scheduler_helper.h` and `.cc`.
//!
//! `base::sequence_manager::SequenceManager` and its observers are not in any
//! crate. The calls that `SchedulerHelper` makes on it are therefore the
//! trait `SequenceManager` of this file, with the types it passes. The
//! control task runner, which the C++ declares as a pure virtual method, is
//! the trait `SchedulerDelegate`.
//!
//! The thread checks of the C++ (`DCHECK_CALLED_ON_VALID_THREAD`) are kept in
//! debug builds: the helper binds to the first thread that uses it, and
//! `attach_to_current_thread` unbinds it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::thread::{self, ThreadId};

use chromium_base::time::{Clock, TimeTicks};

use crate::blink_scheduler_single_thread_task_runner::SingleThreadTaskRunner;
use crate::process_time_override_coordinator::ProcessTimeOverrideCoordinator;

/// `base::TaskObserver`, with the calls that the helper forwards. The
/// `PendingTask` argument of the C++ is not modelled.
pub trait TaskObserver {
    fn will_process_task(&self, was_blocked_or_low_priority: bool);
    fn did_process_task(&self);
}

/// `base::sequence_manager::TaskTimeObserver`, with the calls that the helper
/// forwards.
pub trait TaskTimeObserver {
    fn will_process_task(&self);
    fn did_process_task(&self);
}

/// `base::sequence_manager::TimeDomain`: the clock that a queue uses.
pub trait TimeDomain {
    fn now(&self) -> TimeTicks;
}

/// `base::sequence_manager::WakeUp`. Only the time is modelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WakeUp {
    pub time: TimeTicks,
}

/// `base::sequence_manager::SequenceManager::Observer`: told when a nested run
/// loop begins or ends.
pub trait SequenceManagerObserver {
    fn on_begin_nested_run_loop(&self);
    fn on_exit_nested_run_loop(&self);
}

/// The calls that `SchedulerHelper` makes on `SequenceManager`.
pub trait SequenceManager {
    fn set_work_batch_size(&self, work_batch_size: i32);
    fn set_default_task_runner(
        &self,
        task_runner: Rc<dyn SingleThreadTaskRunner>,
        queue_priority: i32,
    );
    fn get_and_clear_system_is_quiescent_bit(&self) -> bool;
    fn add_task_observer(&self, task_observer: Rc<dyn TaskObserver>);
    fn remove_task_observer(&self, task_observer: &Rc<dyn TaskObserver>);
    fn add_task_time_observer(&self, task_time_observer: Rc<dyn TaskTimeObserver>);
    fn remove_task_time_observer(&self, task_time_observer: &Rc<dyn TaskTimeObserver>);
    fn set_observer(&self, observer: Option<Weak<dyn SequenceManagerObserver>>);
    fn reclaim_memory(&self);
    fn get_next_delayed_wake_up(&self) -> Option<WakeUp>;
    fn set_time_domain(&self, time_domain: Rc<dyn TimeDomain>);
    fn reset_time_domain(&self);
    fn get_tick_clock(&self) -> Rc<dyn Clock>;
    fn now_ticks(&self) -> TimeTicks;
}

/// `SchedulerHelper::Observer`: told when a nested run loop begins or ends.
pub trait SchedulerObserver {
    fn on_begin_nested_run_loop(&self);
    fn on_exit_nested_run_loop(&self);
}

/// The part of `SchedulerHelper` that a subclass provides (`ControlTaskRunner`
/// and `ShutdownAllQueues` in the C++).
pub trait SchedulerDelegate {
    /// `ControlTaskRunner`.
    fn control_task_runner(&self) -> Rc<dyn SingleThreadTaskRunner>;

    /// `ShutdownAllQueues`. Called once, by `shutdown`, before the sequence
    /// manager is released. Does nothing by default.
    fn shutdown_all_queues(&self) {}
}

/// `SchedulerHelper`. The sequence manager is shared, not owned, as the C++
/// field is not owned. All state is behind cells, so that the helper can be
/// shared by `Rc` and be the observer of its own sequence manager.
pub struct SchedulerHelper {
    /// `None` once `shutdown` has run.
    sequence_manager: RefCell<Option<Rc<dyn SequenceManager>>>,
    default_task_runner: RefCell<Option<Rc<dyn SingleThreadTaskRunner>>>,
    observer: RefCell<Option<Weak<dyn SchedulerObserver>>>,
    nested_runloop_depth: Cell<i32>,
    delegate: Box<dyn SchedulerDelegate>,
    /// The thread that the helper is bound to. `None` after
    /// `attach_to_current_thread` has detached it, until it is used again.
    thread_id: Cell<Option<ThreadId>>,
}

impl SchedulerHelper {
    /// Makes a helper for `sequence_manager`. The work batch size is set to 4.
    pub fn new(
        sequence_manager: Rc<dyn SequenceManager>,
        delegate: Box<dyn SchedulerDelegate>,
    ) -> Rc<Self> {
        sequence_manager.set_work_batch_size(4);
        Rc::new(Self {
            sequence_manager: RefCell::new(Some(sequence_manager)),
            default_task_runner: RefCell::new(None),
            observer: RefCell::new(None),
            nested_runloop_depth: Cell::new(0),
            delegate,
            thread_id: Cell::new(None),
        })
    }

    /// The sequence manager. Panics when the helper has been shut down, as the
    /// C++ DCHECKs.
    fn manager(&self) -> Rc<dyn SequenceManager> {
        let manager = self.sequence_manager.borrow().clone();
        match manager {
            Some(manager) => manager,
            None => panic!("SchedulerHelper used after Shutdown()"),
        }
    }

    /// `CheckOnValidThread`: binds the helper to the first thread that calls
    /// it, as the C++ `ThreadChecker` does. Later calls from another thread
    /// fail a `debug_assert!`, as the C++ `DCHECK_CALLED_ON_VALID_THREAD` does.
    pub fn check_on_valid_thread(&self) {
        let current = thread::current().id();
        match self.thread_id.get() {
            Some(bound) => {
                debug_assert_eq!(bound, current, "SchedulerHelper used on another thread")
            }
            None => self.thread_id.set(Some(current)),
        }
    }

    /// `InitDefaultTaskQueue`: sets the default task runner. `queue_priority`
    /// is the priority of the queue that the runner posts to.
    pub fn init_default_task_queue(
        &self,
        queue_priority: i32,
        task_runner: Rc<dyn SingleThreadTaskRunner>,
    ) {
        *self.default_task_runner.borrow_mut() = Some(Rc::clone(&task_runner));
        self.manager()
            .set_default_task_runner(task_runner, queue_priority);
    }

    /// `AttachToCurrentThread`: the helper is bound to the current thread from
    /// now on. It must have a default task runner.
    pub fn attach_to_current_thread(&self) {
        // DETACH_FROM_THREAD: unbind, then bind to the current thread.
        self.thread_id.set(None);
        self.check_on_valid_thread();
        debug_assert!(
            self.default_task_runner.borrow().is_some(),
            "Must be invoked after InitDefaultTaskRunner()."
        );
    }

    /// `Shutdown`: shuts down all queues and releases the sequence manager.
    pub fn shutdown(&self) {
        self.check_on_valid_thread();
        if self.sequence_manager.borrow().is_none() {
            return;
        }
        self.delegate.shutdown_all_queues();
        let manager = self.sequence_manager.borrow_mut().take();
        if let Some(manager) = manager {
            manager.set_observer(None);
        }
    }

    /// `SetWorkBatchSizeForTesting`.
    pub fn set_work_batch_size_for_testing(&self, work_batch_size: i32) {
        self.check_on_valid_thread();
        self.manager().set_work_batch_size(work_batch_size);
    }

    /// `GetAndClearSystemIsQuiescentBit`.
    pub fn get_and_clear_system_is_quiescent_bit(&self) -> bool {
        self.check_on_valid_thread();
        self.manager().get_and_clear_system_is_quiescent_bit()
    }

    /// `AddTaskObserver`. Does nothing after shutdown.
    pub fn add_task_observer(&self, task_observer: Rc<dyn TaskObserver>) {
        self.check_on_valid_thread();
        if let Some(manager) = self.sequence_manager.borrow().clone() {
            manager.add_task_observer(task_observer);
        }
    }

    /// `RemoveTaskObserver`. Does nothing after shutdown.
    pub fn remove_task_observer(&self, task_observer: &Rc<dyn TaskObserver>) {
        self.check_on_valid_thread();
        if let Some(manager) = self.sequence_manager.borrow().clone() {
            manager.remove_task_observer(task_observer);
        }
    }

    /// `AddTaskTimeObserver`. Does nothing after shutdown.
    pub fn add_task_time_observer(&self, task_time_observer: Rc<dyn TaskTimeObserver>) {
        if let Some(manager) = self.sequence_manager.borrow().clone() {
            manager.add_task_time_observer(task_time_observer);
        }
    }

    /// `RemoveTaskTimeObserver`. Does nothing after shutdown.
    pub fn remove_task_time_observer(&self, task_time_observer: &Rc<dyn TaskTimeObserver>) {
        if let Some(manager) = self.sequence_manager.borrow().clone() {
            manager.remove_task_time_observer(task_time_observer);
        }
    }

    /// `SetObserver`: sets the observer of the nested run loops, and makes the
    /// helper the observer of its sequence manager. The helper must be in an
    /// `Rc`, as the sequence manager keeps a weak reference to it.
    pub fn set_observer(self: &Rc<Self>, observer: Option<Weak<dyn SchedulerObserver>>) {
        self.check_on_valid_thread();
        *self.observer.borrow_mut() = observer;
        let weak: Weak<Self> = Rc::downgrade(self);
        let self_observer: Weak<dyn SequenceManagerObserver> = weak;
        self.manager().set_observer(Some(self_observer));
    }

    /// `ReclaimMemory`.
    pub fn reclaim_memory(&self) {
        self.check_on_valid_thread();
        self.manager().reclaim_memory();
    }

    /// `GetNextWakeUp`.
    pub fn get_next_wake_up(&self) -> Option<WakeUp> {
        self.check_on_valid_thread();
        self.manager().get_next_delayed_wake_up()
    }

    /// `SetTimeDomain`.
    pub fn set_time_domain(&self, time_domain: Rc<dyn TimeDomain>) {
        self.check_on_valid_thread();
        self.manager().set_time_domain(time_domain);
    }

    /// `ResetTimeDomain`.
    pub fn reset_time_domain(&self) {
        self.check_on_valid_thread();
        self.manager().reset_time_domain();
    }

    /// `IsInNestedRunloop`.
    pub fn is_in_nested_runloop(&self) -> bool {
        self.check_on_valid_thread();
        self.nested_runloop_depth.get() > 0
    }

    /// `IsShutdown`.
    pub fn is_shutdown(&self) -> bool {
        self.sequence_manager.borrow().is_none()
    }

    /// `DefaultTaskRunner`.
    pub fn default_task_runner(&self) -> Option<Rc<dyn SingleThreadTaskRunner>> {
        self.default_task_runner.borrow().clone()
    }

    /// `ControlTaskRunner`.
    pub fn control_task_runner(&self) -> Rc<dyn SingleThreadTaskRunner> {
        self.delegate.control_task_runner()
    }

    /// `GetClock`: the clock of the sequence manager, or `None` after shutdown.
    pub fn get_clock(&self) -> Option<Rc<dyn Clock>> {
        self.sequence_manager
            .borrow()
            .as_ref()
            .map(|manager| manager.get_tick_clock())
    }

    /// `NowTicks`: the time of the sequence manager, or `TimeTicks::Now()`
    /// after shutdown. In the C++ that is the overridden clock when an
    /// override is active, which is `ProcessTimeOverrideCoordinator::current_ticks`.
    pub fn now_ticks(&self) -> TimeTicks {
        match self.sequence_manager.borrow().as_ref() {
            Some(manager) => manager.now_ticks(),
            None => ProcessTimeOverrideCoordinator::current_ticks(),
        }
    }
}

impl SequenceManagerObserver for SchedulerHelper {
    fn on_begin_nested_run_loop(&self) {
        self.nested_runloop_depth
            .set(self.nested_runloop_depth.get() + 1);
        let observer = self.observer.borrow().clone();
        if let Some(observer) = observer.and_then(|o| o.upgrade()) {
            observer.on_begin_nested_run_loop();
        }
    }

    fn on_exit_nested_run_loop(&self) {
        self.nested_runloop_depth
            .set(self.nested_runloop_depth.get() - 1);
        debug_assert!(self.nested_runloop_depth.get() >= 0);
        let observer = self.observer.borrow().clone();
        if let Some(observer) = observer.and_then(|o| o.upgrade()) {
            observer.on_exit_nested_run_loop();
        }
    }
}

impl Drop for SchedulerHelper {
    /// `~SchedulerHelper`: calls `shutdown`.
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blink_scheduler_single_thread_task_runner::{
        DelayPolicy, DelayedTaskHandle, Location, Task,
    };
    use crate::from_here;
    use chromium_base::time::{TestClock, TimeDelta};
    use std::collections::VecDeque;

    /// The tasks of one sequence. Tasks of a queue that notifies the task
    /// observers are counted by them; control tasks are not.
    #[derive(Default)]
    struct FakeSequence {
        tasks: RefCell<VecDeque<(u64, bool, Task)>>,
        task_observers: RefCell<Vec<Rc<dyn TaskObserver>>>,
        next_id: Cell<u64>,
    }

    impl FakeSequence {
        /// Runs the tasks until none is left, including the ones posted by the
        /// tasks that run.
        fn run_until_idle(&self) {
            loop {
                let next = self.tasks.borrow_mut().pop_front();
                let Some((_, notifies, task)) = next else {
                    break;
                };
                let observers = self.task_observers.borrow().clone();
                if notifies {
                    for observer in &observers {
                        observer.will_process_task(false);
                    }
                }
                task();
                if notifies {
                    for observer in &observers {
                        observer.did_process_task();
                    }
                }
            }
        }

        fn pending_count(&self) -> usize {
            self.tasks.borrow().len()
        }

        /// Removes a pending task. Returns whether it was pending.
        fn cancel(&self, id: u64) -> bool {
            let mut tasks = self.tasks.borrow_mut();
            let before = tasks.len();
            tasks.retain(|(task_id, _, _)| *task_id != id);
            tasks.len() != before
        }
    }

    /// A queue of the fake sequence.
    struct FakeRunner {
        sequence: Rc<FakeSequence>,
        notifies_task_observers: bool,
    }

    impl FakeRunner {
        /// Posts a task, which always succeeds in the fake.
        fn post_ok(&self, task: Task) -> bool {
            self.post(task);
            true
        }

        /// Posts a task and returns its id.
        fn post(&self, task: Task) -> u64 {
            let id = self.sequence.next_id.get();
            self.sequence.next_id.set(id + 1);
            self.sequence
                .tasks
                .borrow_mut()
                .push_back((id, self.notifies_task_observers, task));
            id
        }
    }

    impl SingleThreadTaskRunner for FakeRunner {
        fn post_delayed_task(&self, _from_here: Location, task: Task, _delay: TimeDelta) -> bool {
            self.post_ok(task)
        }

        fn post_non_nestable_delayed_task(
            &self,
            _from_here: Location,
            task: Task,
            _delay: TimeDelta,
        ) -> bool {
            self.post_ok(task)
        }

        fn post_cancelable_delayed_task(
            &self,
            _from_here: Location,
            task: Task,
            _delay: TimeDelta,
        ) -> DelayedTaskHandle {
            let id = self.post(task);
            let sequence = Rc::clone(&self.sequence);
            DelayedTaskHandle::new(Box::new(move || sequence.cancel(id)))
        }

        fn post_cancelable_delayed_task_at(
            &self,
            _from_here: Location,
            task: Task,
            _delayed_run_time: TimeTicks,
            _delay_policy: DelayPolicy,
        ) -> DelayedTaskHandle {
            let id = self.post(task);
            let sequence = Rc::clone(&self.sequence);
            DelayedTaskHandle::new(Box::new(move || sequence.cancel(id)))
        }

        fn post_delayed_task_at(
            &self,
            _from_here: Location,
            task: Task,
            _delayed_run_time: TimeTicks,
            _delay_policy: DelayPolicy,
        ) -> bool {
            self.post_ok(task)
        }

        fn runs_tasks_in_current_sequence(&self) -> bool {
            true
        }

        fn belongs_to_current_thread(&self) -> bool {
            true
        }

        fn delete_or_release_soon_internal(&self, from_here: Location, deleter: Task) -> bool {
            self.post_non_nestable_task(from_here, deleter)
        }
    }

    /// The sequence manager of the tests. Its clock is a test clock, and it
    /// keeps the observers that the helper sets.
    struct FakeSequenceManager {
        sequence: Rc<FakeSequence>,
        clock: Rc<TestClock>,
        work_batch_size: Cell<i32>,
        quiescent_bit: Cell<bool>,
        time_task_observers: RefCell<Vec<Rc<dyn TaskTimeObserver>>>,
        observer: RefCell<Option<Weak<dyn SequenceManagerObserver>>>,
    }

    impl SequenceManager for FakeSequenceManager {
        fn set_work_batch_size(&self, work_batch_size: i32) {
            self.work_batch_size.set(work_batch_size);
        }

        fn set_default_task_runner(
            &self,
            _task_runner: Rc<dyn SingleThreadTaskRunner>,
            _queue_priority: i32,
        ) {
        }

        fn get_and_clear_system_is_quiescent_bit(&self) -> bool {
            self.quiescent_bit.replace(false)
        }

        fn add_task_observer(&self, task_observer: Rc<dyn TaskObserver>) {
            self.sequence
                .task_observers
                .borrow_mut()
                .push(task_observer);
        }

        fn remove_task_observer(&self, task_observer: &Rc<dyn TaskObserver>) {
            self.sequence
                .task_observers
                .borrow_mut()
                .retain(|o| !Rc::ptr_eq(o, task_observer));
        }

        fn add_task_time_observer(&self, task_time_observer: Rc<dyn TaskTimeObserver>) {
            self.time_task_observers
                .borrow_mut()
                .push(task_time_observer);
        }

        fn remove_task_time_observer(&self, task_time_observer: &Rc<dyn TaskTimeObserver>) {
            self.time_task_observers
                .borrow_mut()
                .retain(|o| !Rc::ptr_eq(o, task_time_observer));
        }

        fn set_observer(&self, observer: Option<Weak<dyn SequenceManagerObserver>>) {
            *self.observer.borrow_mut() = observer;
        }

        /// Nothing is cached in the fake, so there is nothing to reclaim.
        fn reclaim_memory(&self) {}

        /// The fake has no delayed tasks.
        fn get_next_delayed_wake_up(&self) -> Option<WakeUp> {
            None
        }

        /// The fake runs every queue on the one test clock.
        fn set_time_domain(&self, _time_domain: Rc<dyn TimeDomain>) {}

        fn reset_time_domain(&self) {}

        fn get_tick_clock(&self) -> Rc<dyn Clock> {
            Rc::clone(&self.clock) as Rc<dyn Clock>
        }

        fn now_ticks(&self) -> TimeTicks {
            self.clock.now_ticks()
        }
    }

    /// The control task runner of the tests. Its tasks do not notify the task
    /// observers.
    struct FakeDelegate {
        control_runner: Rc<FakeRunner>,
    }

    impl SchedulerDelegate for FakeDelegate {
        fn control_task_runner(&self) -> Rc<dyn SingleThreadTaskRunner> {
            Rc::clone(&self.control_runner) as Rc<dyn SingleThreadTaskRunner>
        }
    }

    /// The fixture: a helper with a default and a control runner on a fake
    /// sequence. Like the C++ fixture, it runs the tasks that remain when it
    /// is dropped, and checks that none is left.
    struct Fixture {
        sequence: Rc<FakeSequence>,
        helper: Rc<SchedulerHelper>,
        default_runner: Rc<FakeRunner>,
        control_runner: Rc<FakeRunner>,
    }

    impl Fixture {
        fn new() -> Self {
            let sequence = Rc::new(FakeSequence::default());
            let default_runner = Rc::new(FakeRunner {
                sequence: Rc::clone(&sequence),
                notifies_task_observers: true,
            });
            let control_runner = Rc::new(FakeRunner {
                sequence: Rc::clone(&sequence),
                notifies_task_observers: false,
            });
            let manager = Rc::new(FakeSequenceManager {
                sequence: Rc::clone(&sequence),
                clock: Rc::new(TestClock::default()),
                work_batch_size: Cell::new(0),
                quiescent_bit: Cell::new(false),
                time_task_observers: RefCell::new(Vec::new()),
                observer: RefCell::new(None),
            });
            let helper = SchedulerHelper::new(
                manager as Rc<dyn SequenceManager>,
                Box::new(FakeDelegate {
                    control_runner: Rc::clone(&control_runner),
                }),
            );
            helper.init_default_task_queue(
                0,
                Rc::clone(&default_runner) as Rc<dyn SingleThreadTaskRunner>,
            );
            Self {
                sequence,
                helper,
                default_runner,
                control_runner,
            }
        }

        fn run_until_idle(&self) {
            self.sequence.run_until_idle();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.sequence.run_until_idle();
            assert_eq!(self.sequence.pending_count(), 0);
        }
    }

    /// A task observer that counts the calls.
    #[derive(Default)]
    struct MockTaskObserver {
        will_process: Cell<usize>,
        did_process: Cell<usize>,
    }

    impl TaskObserver for MockTaskObserver {
        fn will_process_task(&self, _was_blocked_or_low_priority: bool) {
            self.will_process.set(self.will_process.get() + 1);
        }

        fn did_process_task(&self) {
            self.did_process.set(self.did_process.get() + 1);
        }
    }

    #[test]
    fn test_post_default_task() {
        let fixture = Fixture::new();
        let run_order = Rc::new(RefCell::new(Vec::new()));
        for name in ["D1", "D2", "D3", "D4"] {
            let run_order = Rc::clone(&run_order);
            fixture.default_runner.post_delayed_task(
                from_here!(),
                Box::new(move || run_order.borrow_mut().push(name)),
                TimeDelta::default(),
            );
        }
        fixture.run_until_idle();
        assert_eq!(*run_order.borrow(), ["D1", "D2", "D3", "D4"]);
    }

    #[test]
    fn test_reentrant_task() {
        fn append_reentrant(
            runner: Rc<FakeRunner>,
            run_order: Rc<RefCell<Vec<i32>>>,
            reentrant_count: Rc<Cell<i32>>,
            max_reentrant_count: i32,
        ) {
            let value = reentrant_count.get();
            run_order.borrow_mut().push(value);
            reentrant_count.set(value + 1);
            if reentrant_count.get() < max_reentrant_count {
                let next_runner = Rc::clone(&runner);
                runner.post_delayed_task(
                    from_here!(),
                    Box::new(move || {
                        append_reentrant(
                            next_runner,
                            run_order,
                            reentrant_count,
                            max_reentrant_count,
                        )
                    }),
                    TimeDelta::default(),
                );
            }
        }

        let fixture = Fixture::new();
        let count = Rc::new(Cell::new(0));
        let run_order = Rc::new(RefCell::new(Vec::new()));
        let runner = Rc::clone(&fixture.default_runner);
        let (order, counter) = (Rc::clone(&run_order), Rc::clone(&count));
        fixture.default_runner.post_delayed_task(
            from_here!(),
            Box::new(move || append_reentrant(runner, order, counter, 5)),
            TimeDelta::default(),
        );
        fixture.run_until_idle();
        assert_eq!(*run_order.borrow(), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn is_shutdown() {
        let fixture = Fixture::new();
        assert!(!fixture.helper.is_shutdown());
        fixture.helper.shutdown();
        assert!(fixture.helper.is_shutdown());
    }

    #[test]
    fn get_number_of_pending_tasks() {
        let fixture = Fixture::new();
        let run_order = Rc::new(RefCell::new(Vec::new()));
        for name in ["D1", "D2"] {
            let run_order = Rc::clone(&run_order);
            fixture
                .helper
                .default_task_runner()
                .expect("default task runner")
                .post_delayed_task(
                    from_here!(),
                    Box::new(move || run_order.borrow_mut().push(name)),
                    TimeDelta::default(),
                );
        }
        let run_order_c = Rc::clone(&run_order);
        fixture.helper.control_task_runner().post_delayed_task(
            from_here!(),
            Box::new(move || run_order_c.borrow_mut().push("C1")),
            TimeDelta::default(),
        );
        assert_eq!(fixture.sequence.pending_count(), 3);
        fixture.run_until_idle();
        assert_eq!(fixture.sequence.pending_count(), 0);
        assert_eq!(run_order.borrow().len(), 3);
    }

    #[test]
    fn observers_notified_for_default_task_runner() {
        let fixture = Fixture::new();
        let observer = Rc::new(MockTaskObserver::default());
        let observer_dyn = Rc::clone(&observer) as Rc<dyn TaskObserver>;
        fixture.helper.add_task_observer(Rc::clone(&observer_dyn));
        fixture.default_runner.post_delayed_task(
            from_here!(),
            Box::new(|| {}),
            TimeDelta::default(),
        );
        fixture.run_until_idle();
        assert_eq!(observer.will_process.get(), 1);
        assert_eq!(observer.did_process.get(), 1);
        fixture.helper.remove_task_observer(&observer_dyn);
    }

    #[test]
    fn observers_not_notified_for_control_task_queue() {
        let fixture = Fixture::new();
        let observer = Rc::new(MockTaskObserver::default());
        let observer_dyn = Rc::clone(&observer) as Rc<dyn TaskObserver>;
        fixture.helper.add_task_observer(Rc::clone(&observer_dyn));
        fixture.control_runner.post_delayed_task(
            from_here!(),
            Box::new(|| {}),
            TimeDelta::default(),
        );
        fixture.run_until_idle();
        assert_eq!(observer.will_process.get(), 0);
        assert_eq!(observer.did_process.get(), 0);
        fixture.helper.remove_task_observer(&observer_dyn);
    }
}
