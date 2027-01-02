// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `third_party/blink/renderer/platform/scheduler/common/auto_advancing_virtual_time_domain.h` and `.cc`.
//!
//! The C++ class is a `TimeDomain` and a `TaskObserver` of the sequence manager.
//! The sequence manager is in no crate. The traits of `third-party-blink-s5`
//! stand for it: its `TimeDomain` has only `now`, and its `TaskObserver` has
//! no `PendingTask`. So the calls that the sequence manager makes on the domain
//! are inherent methods here, and the trait impls give the rest.
//!
//! The helper keeps its task observers as strong references. The domain
//! therefore registers a small target that holds a `Weak` to the domain, and
//! the domain holds the helper as a `Weak`, so that there is no cycle.
//!
//! The C++ `NotifyPolicyChanged` asks the sequence manager to look at its
//! wake-ups again. The sequence manager trait has no such call, so the override
//! callback does nothing here. The sequence manager asks the domain for the next
//! wake-up itself, through [`AutoAdvancingVirtualTimeDomain::maybe_fast_forward_to_wake_up`].

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::{Time, TimeTicks};
use third_party_blink_s5::process_time_override_coordinator::{
    ProcessTimeOverrideCoordinator, ScopedOverride,
};
use third_party_blink_s5::scheduler_helper::{SchedulerHelper, TaskObserver, TimeDomain, WakeUp};

/// The task observer that the helper holds. It passes the calls on to the
/// domain while the domain lives.
struct TaskObserverTarget {
    domain: Weak<AutoAdvancingVirtualTimeDomain>,
}

impl TaskObserver for TaskObserverTarget {
    fn will_process_task(&self, was_blocked_or_low_priority: bool) {
        if let Some(domain) = self.domain.upgrade() {
            domain.will_process_task(was_blocked_or_low_priority);
        }
    }

    fn did_process_task(&self) {
        if let Some(domain) = self.domain.upgrade() {
            domain.did_process_task();
        }
    }
}

/// `scheduler::AutoAdvancingVirtualTimeDomain`.
pub struct AutoAdvancingVirtualTimeDomain {
    /// The number of tasks that have run since virtual time last advanced.
    task_starvation_count: Cell<i32>,
    /// The most starved tasks allowed before virtual time advances. Zero
    /// allows infinite starvation.
    max_task_starvation_count: Cell<i32>,
    can_advance_virtual_time: Cell<bool>,
    /// The helper, not owned. `None` after `shut_down`.
    helper: RefCell<Option<Weak<SchedulerHelper>>>,
    /// The observer that the helper holds for this domain.
    task_observer: Rc<dyn TaskObserver>,
    /// Virtual time that was asked for but is past the fence. Null if none.
    requested_next_virtual_time: Cell<TimeTicks>,
    /// Upper limit on how far virtual time may advance. Null if none.
    virtual_time_fence: Cell<TimeTicks>,
    time_override: Rc<ScopedOverride>,
    initial_ticks: TimeTicks,
}

impl AutoAdvancingVirtualTimeDomain {
    /// The constructor of the C++ class. The domain starts the process clock
    /// override at `initial_time` and `initial_time_ticks`, and observes the
    /// tasks of `helper`.
    pub fn new(
        initial_time: Time,
        initial_time_ticks: TimeTicks,
        helper: &Rc<SchedulerHelper>,
    ) -> Rc<Self> {
        let domain = Rc::new_cyclic(|weak: &Weak<Self>| {
            // `NotifyPolicyChanged` is not modelled; see the module docs.
            let time_override = ProcessTimeOverrideCoordinator::create_override(
                initial_time,
                initial_time_ticks,
                || {},
            );
            let initial_ticks = time_override.now_ticks();
            let task_observer: Rc<dyn TaskObserver> = Rc::new(TaskObserverTarget {
                domain: weak.clone(),
            });
            Self {
                task_starvation_count: Cell::new(0),
                max_task_starvation_count: Cell::new(0),
                can_advance_virtual_time: Cell::new(true),
                helper: RefCell::new(Some(Rc::downgrade(helper))),
                task_observer,
                requested_next_virtual_time: Cell::new(TimeTicks::default()),
                virtual_time_fence: Cell::new(TimeTicks::default()),
                time_override,
                initial_ticks,
            }
        });
        helper.add_task_observer(Rc::clone(&domain.task_observer));
        domain
    }

    /// The helper of the domain, if it is still alive and the domain has not
    /// been shut down.
    fn helper(&self) -> Option<Rc<SchedulerHelper>> {
        self.helper.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// Ends the helper's observation of the domain. Does nothing if the domain
    /// has already been detached.
    fn detach(&self) {
        let helper = self
            .helper
            .borrow_mut()
            .take()
            .and_then(|weak| weak.upgrade());
        if let Some(helper) = helper {
            helper.remove_task_observer(&self.task_observer);
        }
    }

    /// `ShutDown`: detaches from the helper while it is still alive.
    pub fn shut_down(&self) {
        self.detach();
    }

    /// `SetCanAdvanceVirtualTime`: controls whether virtual time may advance
    /// when the sequence manager runs out of immediate work.
    pub fn set_can_advance_virtual_time(&self, can_advance_virtual_time: bool) {
        self.can_advance_virtual_time.set(can_advance_virtual_time);
        // The C++ calls NotifyPolicyChanged here; see the module docs.
    }

    /// `SetMaxVirtualTimeTaskStarvationCount`. Zero allows infinite starvation,
    /// and also clears the count.
    pub fn set_max_virtual_time_task_starvation_count(&self, max_task_starvation_count: i32) {
        self.max_task_starvation_count
            .set(max_task_starvation_count);
        if max_task_starvation_count == 0 {
            self.task_starvation_count.set(0);
        }
    }

    /// `SetVirtualTimeFence`: virtual time may not advance past `fence`. A
    /// time that was asked for past the old fence is tried again.
    pub fn set_virtual_time_fence(&self, virtual_time_fence: TimeTicks) {
        self.virtual_time_fence.set(virtual_time_fence);
        let requested = self.requested_next_virtual_time.get();
        if !requested.is_null() {
            self.maybe_advance_virtual_time(requested);
        }
    }

    /// `MaybeAdvanceVirtualTime`: moves virtual time to `new_virtual_time`,
    /// or to the fence if that comes first. Returns true if time advanced.
    pub fn maybe_advance_virtual_time(&self, mut new_virtual_time: TimeTicks) -> bool {
        // Do not advance past the end of the fence.
        let fence = self.virtual_time_fence.get();
        if !fence.is_null() && new_virtual_time > fence {
            self.requested_next_virtual_time.set(new_virtual_time);
            new_virtual_time = fence;
        } else {
            self.requested_next_virtual_time.set(TimeTicks::default());
        }

        // A virtual time pauser may try to advance time to a value from the past.
        if new_virtual_time <= self.now_ticks() {
            return false;
        }

        self.time_override.try_advancing_time(new_virtual_time) == new_virtual_time
    }

    /// `NowTicks`: the overridden ticks of the process.
    pub fn now_ticks(&self) -> TimeTicks {
        self.time_override.now_ticks()
    }

    /// `MaybeFastForwardToWakeUp`: called by the sequence manager when it has
    /// no immediate work. Advances virtual time to `wakeup` if allowed. Returns
    /// true if time advanced.
    pub fn maybe_fast_forward_to_wake_up(
        &self,
        wakeup: Option<WakeUp>,
        _quit_when_idle_requested: bool,
    ) -> bool {
        if !self.can_advance_virtual_time.get() {
            return false;
        }

        let Some(wakeup) = wakeup else {
            return false;
        };

        if self.maybe_advance_virtual_time(wakeup.time) {
            self.task_starvation_count.set(0);
            return true;
        }

        false
    }

    /// `GetName`.
    pub fn get_name(&self) -> &'static str {
        "AutoAdvancingVirtualTimeDomain"
    }

    /// `WillProcessTask`: does nothing.
    pub fn will_process_task(&self, _was_blocked_or_low_priority: bool) {}

    /// `DidProcessTask`: after too many tasks, advances virtual time to the
    /// next wake-up, so that delayed tasks are not starved.
    pub fn did_process_task(&self) {
        let max_task_starvation_count = self.max_task_starvation_count.get();
        if max_task_starvation_count == 0 {
            return;
        }
        let count = self.task_starvation_count.get().saturating_add(1);
        self.task_starvation_count.set(count);
        if count < max_task_starvation_count {
            return;
        }

        // Delayed tasks are being excessively starved, so allow virtual time to
        // advance.
        let wake_up = self.helper().and_then(|helper| helper.get_next_wake_up());
        if let Some(wake_up) = wake_up {
            if self.maybe_advance_virtual_time(wake_up.time) {
                self.task_starvation_count.set(0);
            }
        }
    }

    /// `task_starvation_count()`.
    pub fn task_starvation_count(&self) -> i32 {
        self.task_starvation_count.get()
    }

    /// `InitialTicks()`.
    pub fn initial_ticks(&self) -> TimeTicks {
        self.initial_ticks
    }
}

impl TimeDomain for AutoAdvancingVirtualTimeDomain {
    /// `NowTicks`, as the sequence manager reads the clock of the domain.
    fn now(&self) -> TimeTicks {
        self.now_ticks()
    }
}

impl Drop for AutoAdvancingVirtualTimeDomain {
    /// `~AutoAdvancingVirtualTimeDomain`: removes the observer from the helper
    /// if the helper is still alive.
    fn drop(&mut self) {
        self.detach();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::{Rc, Weak};

    use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
    use third_party_blink_s5::blink_scheduler_single_thread_task_runner::{
        DelayPolicy, DelayedTaskHandle, Location, SingleThreadTaskRunner, Task,
    };
    use third_party_blink_s5::process_time_override_coordinator::ProcessTimeOverrideCoordinator;
    use third_party_blink_s5::scheduler_helper::{
        SchedulerDelegate, SequenceManager, SequenceManagerObserver, TaskObserver,
        TaskTimeObserver, TimeDomain, WakeUp,
    };

    use super::*;

    /// The time of the process clock, which the domain overrides.
    fn current_ticks() -> TimeTicks {
        ProcessTimeOverrideCoordinator::current_ticks()
    }

    /// A delayed task of the fake sequence.
    struct Delayed {
        due: TimeTicks,
        sequence_number: u64,
        task: Task,
    }

    /// The queues of the fake sequence manager. Its tasks run in
    /// [`run_until_idle`]. Immediate tasks run in the order they were posted;
    /// delayed tasks move to the immediate queue when they are due, ordered by
    /// due time and then by post order.
    #[derive(Default)]
    struct FakeSequence {
        immediate: RefCell<VecDeque<Task>>,
        delayed: RefCell<Vec<Delayed>>,
        next_sequence_number: Cell<u64>,
        task_observers: RefCell<Vec<Rc<dyn TaskObserver>>>,
    }

    impl FakeSequence {
        fn post_task(&self, task: Task) {
            self.immediate.borrow_mut().push_back(task);
        }

        fn post_delayed_at(&self, task: Task, due: TimeTicks) {
            let sequence_number = self.next_sequence_number.get();
            self.next_sequence_number.set(sequence_number + 1);
            self.delayed.borrow_mut().push(Delayed {
                due,
                sequence_number,
                task,
            });
        }

        fn post_delayed(&self, task: Task, delay: TimeDelta) {
            self.post_delayed_at(task, current_ticks() + delay);
        }

        /// The time of the earliest delayed task.
        fn next_wake_up(&self) -> Option<TimeTicks> {
            self.delayed
                .borrow()
                .iter()
                .map(|delayed| delayed.due)
                .min()
        }

        /// Moves the delayed tasks that are due into the immediate queue.
        fn move_due_tasks(&self) {
            let now = current_ticks();
            let mut due = Vec::new();
            {
                let mut delayed = self.delayed.borrow_mut();
                let (ready, waiting): (Vec<Delayed>, Vec<Delayed>) =
                    delayed.drain(..).partition(|task| task.due <= now);
                *delayed = waiting;
                due.extend(ready);
            }
            due.sort_by_key(|task| (task.due, task.sequence_number));
            let mut immediate = self.immediate.borrow_mut();
            for task in due {
                immediate.push_back(task.task);
            }
        }
    }

    /// Runs the tasks of `sequence` until none is left. Like the sequence
    /// manager, it calls the task observers after each task, and when it has
    /// no work it asks `domain` to fast-forward to the next delayed task.
    fn run_until_idle(sequence: &FakeSequence, domain: &AutoAdvancingVirtualTimeDomain) {
        loop {
            sequence.move_due_tasks();
            let task = sequence.immediate.borrow_mut().pop_front();
            match task {
                Some(task) => {
                    task();
                    let observers = sequence.task_observers.borrow().clone();
                    for observer in observers {
                        observer.did_process_task();
                    }
                }
                None => {
                    let Some(next) = sequence.next_wake_up() else {
                        break;
                    };
                    if !domain.maybe_fast_forward_to_wake_up(Some(WakeUp { time: next }), false) {
                        break;
                    }
                }
            }
        }
    }

    /// The clock of the fake sequence manager: the process clock.
    struct OverrideClock;

    impl Clock for OverrideClock {
        fn now(&self) -> Time {
            ProcessTimeOverrideCoordinator::current_time()
        }
        fn now_ticks(&self) -> TimeTicks {
            current_ticks()
        }
    }

    /// The fake sequence manager. The time domain is not stored here: the
    /// fixture gives the domain to [`run_until_idle`] itself, because the
    /// trait of the sequence manager has no fast-forward call.
    struct FakeSequenceManager {
        sequence: Rc<FakeSequence>,
        clock: Rc<OverrideClock>,
    }

    impl SequenceManager for FakeSequenceManager {
        fn set_work_batch_size(&self, _work_batch_size: i32) {}

        fn set_default_task_runner(
            &self,
            _task_runner: Rc<dyn SingleThreadTaskRunner>,
            _queue_priority: i32,
        ) {
        }

        fn get_and_clear_system_is_quiescent_bit(&self) -> bool {
            false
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
                .retain(|observer| !Rc::ptr_eq(observer, task_observer));
        }

        /// The tests do not observe task times.
        fn add_task_time_observer(&self, _task_time_observer: Rc<dyn TaskTimeObserver>) {}

        fn remove_task_time_observer(&self, _task_time_observer: &Rc<dyn TaskTimeObserver>) {}

        /// The tests have no nested run loops to observe.
        fn set_observer(&self, _observer: Option<Weak<dyn SequenceManagerObserver>>) {}

        fn reclaim_memory(&self) {}

        fn get_next_delayed_wake_up(&self) -> Option<WakeUp> {
            self.sequence.next_wake_up().map(|time| WakeUp { time })
        }

        fn set_time_domain(&self, _time_domain: Rc<dyn TimeDomain>) {}

        fn reset_time_domain(&self) {}

        fn get_tick_clock(&self) -> Rc<dyn Clock> {
            Rc::clone(&self.clock) as Rc<dyn Clock>
        }

        fn now_ticks(&self) -> TimeTicks {
            current_ticks()
        }
    }

    /// The control task runner. Its tasks go to the same fake sequence. The
    /// tests never cancel its tasks, so a handle cannot cancel anything.
    struct FakeRunner {
        sequence: Rc<FakeSequence>,
    }

    impl SingleThreadTaskRunner for FakeRunner {
        fn post_delayed_task(&self, _from_here: Location, task: Task, delay: TimeDelta) -> bool {
            self.sequence.post_delayed(task, delay);
            true
        }

        fn post_non_nestable_delayed_task(
            &self,
            _from_here: Location,
            task: Task,
            delay: TimeDelta,
        ) -> bool {
            self.sequence.post_delayed(task, delay);
            true
        }

        fn post_cancelable_delayed_task(
            &self,
            _from_here: Location,
            task: Task,
            delay: TimeDelta,
        ) -> DelayedTaskHandle {
            self.sequence.post_delayed(task, delay);
            DelayedTaskHandle::new(Box::new(|| false))
        }

        fn post_cancelable_delayed_task_at(
            &self,
            _from_here: Location,
            task: Task,
            delayed_run_time: TimeTicks,
            _delay_policy: DelayPolicy,
        ) -> DelayedTaskHandle {
            self.sequence.post_delayed_at(task, delayed_run_time);
            DelayedTaskHandle::new(Box::new(|| false))
        }

        fn post_delayed_task_at(
            &self,
            _from_here: Location,
            task: Task,
            delayed_run_time: TimeTicks,
            _delay_policy: DelayPolicy,
        ) -> bool {
            self.sequence.post_delayed_at(task, delayed_run_time);
            true
        }

        fn runs_tasks_in_current_sequence(&self) -> bool {
            true
        }

        fn belongs_to_current_thread(&self) -> bool {
            true
        }

        fn delete_or_release_soon_internal(&self, _from_here: Location, deleter: Task) -> bool {
            self.sequence.post_task(deleter);
            true
        }
    }

    struct FakeDelegate {
        control_runner: Rc<FakeRunner>,
    }

    impl SchedulerDelegate for FakeDelegate {
        fn control_task_runner(&self) -> Rc<dyn SingleThreadTaskRunner> {
            Rc::clone(&self.control_runner) as Rc<dyn SingleThreadTaskRunner>
        }
    }

    /// The fixture of the C++ `SetUp`: a helper on the fake sequence, and the
    /// domain with the initial time of the C++ test.
    struct Fixture {
        sequence: Rc<FakeSequence>,
        helper: Rc<SchedulerHelper>,
        domain: Rc<AutoAdvancingVirtualTimeDomain>,
        initial_time: Time,
        initial_time_ticks: TimeTicks,
    }

    impl Fixture {
        fn new() -> Self {
            let sequence = Rc::new(FakeSequence::default());
            let manager: Rc<dyn SequenceManager> = Rc::new(FakeSequenceManager {
                sequence: Rc::clone(&sequence),
                clock: Rc::new(OverrideClock),
            });
            let helper = SchedulerHelper::new(
                manager,
                Box::new(FakeDelegate {
                    control_runner: Rc::new(FakeRunner {
                        sequence: Rc::clone(&sequence),
                    }),
                }),
            );
            // The default runner is the one of the fake sequence. Its queue
            // priority is not modelled, as the fake has one queue.
            helper.init_default_task_queue(
                0,
                Rc::new(FakeRunner {
                    sequence: Rc::clone(&sequence),
                }),
            );
            helper.attach_to_current_thread();

            let initial_time = Time::UNIX_EPOCH + TimeDelta::from_secs(100);
            let initial_time_ticks = TimeTicks::from_origin(TimeDelta::from_millis(5));
            let domain =
                AutoAdvancingVirtualTimeDomain::new(initial_time, initial_time_ticks, &helper);
            helper.set_time_domain(Rc::clone(&domain) as Rc<dyn TimeDomain>);

            Self {
                sequence,
                helper,
                domain,
                initial_time,
                initial_time_ticks,
            }
        }

        fn run(&self) {
            run_until_idle(&self.sequence, &self.domain);
        }
    }

    impl Drop for Fixture {
        /// Like the C++ `TearDown`: the time domain is reset, and the tasks that
        /// remain are dropped outside the queue borrows.
        fn drop(&mut self) {
            self.helper.reset_time_domain();
            let immediate = std::mem::take(&mut *self.sequence.immediate.borrow_mut());
            drop(immediate);
            let delayed = std::mem::take(&mut *self.sequence.delayed.borrow_mut());
            drop(delayed);
        }
    }

    /// `RepostingTask`: counts a run, and posts another run until the count
    /// reaches `max_count`.
    fn reposting_task(sequence: Rc<FakeSequence>, max_count: i32, count: Rc<Cell<i32>>) {
        let next = count.get() + 1;
        count.set(next);
        if next >= max_count {
            return;
        }
        let next_sequence = Rc::clone(&sequence);
        let next_count = Rc::clone(&count);
        sequence.post_task(Box::new(move || {
            reposting_task(next_sequence, max_count, next_count)
        }));
    }

    #[test]
    fn max_virtual_time_task_starvation_count_one_hundred() {
        let fixture = Fixture::new();
        fixture.domain.set_can_advance_virtual_time(true);
        fixture
            .domain
            .set_max_virtual_time_task_starvation_count(100);

        let count = Rc::new(Cell::new(0));
        let delayed_task_run_at_count = Rc::new(Cell::new(0));
        reposting_task(Rc::clone(&fixture.sequence), 1000, Rc::clone(&count));
        let delayed_count = Rc::clone(&count);
        let delayed_out = Rc::clone(&delayed_task_run_at_count);
        fixture.sequence.post_delayed(
            Box::new(move || delayed_out.set(delayed_count.get())),
            TimeDelta::from_millis(10),
        );

        fixture.run();

        assert_eq!(1000, count.get());
        assert_eq!(102, delayed_task_run_at_count.get());
    }

    #[test]
    fn max_virtual_time_task_starvation_count_zero() {
        let fixture = Fixture::new();
        fixture.domain.set_can_advance_virtual_time(true);
        fixture.domain.set_max_virtual_time_task_starvation_count(0);

        let count = Rc::new(Cell::new(0));
        let delayed_task_run_at_count = Rc::new(Cell::new(0));
        reposting_task(Rc::clone(&fixture.sequence), 1000, Rc::clone(&count));
        let delayed_count = Rc::clone(&count);
        let delayed_out = Rc::clone(&delayed_task_run_at_count);
        fixture.sequence.post_delayed(
            Box::new(move || delayed_out.set(delayed_count.get())),
            TimeDelta::from_millis(10),
        );

        fixture.run();

        assert_eq!(1000, count.get());
        // If the initial count had been higher, the delayed task could have been
        // arbitrarily delayed.
        assert_eq!(1000, delayed_task_run_at_count.get());
    }

    #[test]
    fn task_starvation_count_increments() {
        let fixture = Fixture::new();
        fixture
            .domain
            .set_max_virtual_time_task_starvation_count(100);
        assert_eq!(0, fixture.domain.task_starvation_count());
        fixture.domain.did_process_task();
        assert_eq!(1, fixture.domain.task_starvation_count());
    }

    #[test]
    fn task_starvation_count_not_increments() {
        let fixture = Fixture::new();
        fixture.domain.set_max_virtual_time_task_starvation_count(0);
        assert_eq!(0, fixture.domain.task_starvation_count());
        fixture.domain.did_process_task();
        assert_eq!(0, fixture.domain.task_starvation_count());
    }

    #[test]
    fn task_starvation_count_resets() {
        let fixture = Fixture::new();
        fixture
            .domain
            .set_max_virtual_time_task_starvation_count(100);
        fixture.domain.did_process_task();
        assert_eq!(1, fixture.domain.task_starvation_count());
        fixture.domain.set_max_virtual_time_task_starvation_count(0);
        assert_eq!(0, fixture.domain.task_starvation_count());
    }

    #[test]
    fn base_time_overriden() {
        let fixture = Fixture::new();
        assert_eq!(
            ProcessTimeOverrideCoordinator::current_time(),
            fixture.initial_time
        );

        // Make time advance.
        let delay = TimeDelta::from_millis(10);
        let task_run = Rc::new(Cell::new(false));
        let task_run_out = Rc::clone(&task_run);
        fixture
            .sequence
            .post_delayed(Box::new(move || task_run_out.set(true)), delay);
        fixture.run();

        assert_eq!(
            ProcessTimeOverrideCoordinator::current_time(),
            fixture.initial_time + delay
        );
        assert!(task_run.get());
    }

    #[test]
    fn base_time_ticks_overriden() {
        let fixture = Fixture::new();
        assert_eq!(current_ticks(), fixture.initial_time_ticks);

        // Make time advance.
        let delay = TimeDelta::from_millis(20);
        let task_run = Rc::new(Cell::new(false));
        let task_run_out = Rc::clone(&task_run);
        fixture
            .sequence
            .post_delayed(Box::new(move || task_run_out.set(true)), delay);
        fixture.run();

        assert_eq!(current_ticks(), fixture.initial_time_ticks + delay);
        assert!(task_run.get());
    }

    #[test]
    fn get_next_wake_up_handles_past_run_time() {
        let fixture = Fixture::new();
        // Post a task for t+10ms.
        let task_run = Rc::new(Cell::new(false));
        let task_run_out = Rc::clone(&task_run);
        fixture.sequence.post_delayed(
            Box::new(move || task_run_out.set(true)),
            TimeDelta::from_millis(10),
        );

        // Advance virtual time past the task time to t+100ms.
        fixture
            .domain
            .maybe_advance_virtual_time(fixture.initial_time_ticks + TimeDelta::from_millis(100));

        // The task at t+10ms is due, so it should run immediately.
        let next_wake_up = fixture
            .sequence
            .next_wake_up()
            .expect("the delayed task is pending");
        assert!(current_ticks() >= next_wake_up);

        fixture.run();
        assert!(task_run.get());
    }
}
