// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/scheduler_task_runner.h` and `.cc`: a
//! sequenced task runner that posts its tasks to one sequence of the GPU
//! scheduler.
//!
//! The C++ class is a `base::SequencedTaskRunner` that any thread may post to.
//! Its tasks are `Send` here, because the scheduler's task graph stores `Send`
//! closures. So [`SchedulerTaskRunner`] is a type of its own, with
//! [`SendOnceClosure`] tasks, and it does not implement the trait
//! [`SequencedTaskRunner`], whose closures are not `Send`.
//!
//! The calls that the C++ makes on `gpu::Scheduler` are the trait
//! [`ScheduleTaskSink`], which `crate::scheduler::Scheduler` implements.
//!
//! The C++ `base::SequencedTaskRunner` is not in `chromium-base`, so the
//! trait [`SequencedTaskRunner`] stays as the interface of the other crates
//! that post `OnceClosure`s.

use std::cell::Cell;
use std::panic::Location;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use chromium_base::time::TimeDelta;
use gpu_command_buffer_s2::sequence_id::SequenceId;

/// `base::OnceClosure`: a task that runs at most once.
pub type OnceClosure = Box<dyn FnOnce()>;

/// A task that may run on another thread: the closure of the scheduler's task
/// graph.
pub type SendOnceClosure = Box<dyn FnOnce() + Send>;

/// The part of `base::SequencedTaskRunner` that the C++ `SchedulerTaskRunner`
/// overrides, and the base class methods that call them. This trait is for
/// tasks that stay on one thread.
pub trait SequencedTaskRunner {
    /// `PostDelayedTask`. Returns false if the task was not accepted.
    fn post_delayed_task(
        &self,
        from_here: &Location<'_>,
        task: OnceClosure,
        delay: TimeDelta,
    ) -> bool;

    /// `PostNonNestableDelayedTask`. Returns false if the task was not
    /// accepted.
    fn post_non_nestable_delayed_task(
        &self,
        from_here: &Location<'_>,
        task: OnceClosure,
        delay: TimeDelta,
    ) -> bool;

    /// `RunsTasksInCurrentSequence`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `base::TaskRunner::PostTask`: a delayed task with no delay.
    fn post_task(&self, from_here: &Location<'_>, task: OnceClosure) -> bool {
        self.post_delayed_task(from_here, task, TimeDelta::ZERO)
    }

    /// `base::TaskRunner::PostNonNestableTask`: a non-nestable task with no
    /// delay.
    fn post_non_nestable_task(&self, from_here: &Location<'_>, task: OnceClosure) -> bool {
        self.post_non_nestable_delayed_task(from_here, task, TimeDelta::ZERO)
    }
}

/// The calls of `gpu::Scheduler` that the task runner makes:
/// `Scheduler::ScheduleTask(SequenceId, base::OnceClosure)`. The scheduler may
/// be used from any thread, so the sink is `Send + Sync`.
pub trait ScheduleTaskSink: Send + Sync {
    /// Schedules `task` on the sequence `sequence_id`. The sequence runs its
    /// tasks in the order they are scheduled.
    fn schedule_task(&self, sequence_id: SequenceId, task: SendOnceClosure);
}

thread_local! {
    /// `current_task_runner` of the C++ file, as the sequence ID of the task
    /// that is running on this thread. The C++ keeps a pointer to the runner;
    /// the only use of it is the sequence ID, so the ID is kept instead.
    static CURRENT_SEQUENCE_ID: Cell<Option<SequenceId>> = const { Cell::new(None) };
}

/// `gpu::SchedulerTaskRunner`: a sequenced task runner for one `SequenceId`
/// of the GPU scheduler. It does not support delayed tasks, and tasks that it
/// runs do not support nested run loops. It may be used from any thread.
pub struct SchedulerTaskRunner {
    /// The scheduler that the tasks go to. `None` after [`Self::shut_down`].
    /// The C++ keeps a raw pointer, which `ShutDown()` must clear before the
    /// scheduler is destroyed. A `Weak` pointer needs no such call: once the
    /// scheduler is gone, posting fails.
    scheduler: Mutex<Option<Weak<dyn ScheduleTaskSink>>>,
    sequence_id: SequenceId,
    /// The runner itself. A posted task takes a strong reference from here,
    /// as the C++ `BindOnce(&RunTask, this)` retains the refcounted `this`.
    me: Weak<Self>,
}

/// Holds the thread's current sequence ID while a task runs. It restores the
/// previous value when it is dropped, as `base::AutoReset` does.
struct RunningGuard {
    previous: Option<SequenceId>,
}

impl RunningGuard {
    fn enter(sequence_id: SequenceId) -> Self {
        let previous = CURRENT_SEQUENCE_ID.with(|current| current.replace(Some(sequence_id)));
        // The C++ `AutoReset(&current_task_runner, this, nullptr)` has
        // `DCHECK_EQ(original_value_, nullptr)`. Scheduler doesn't nest tasks, so
        // we don't support nesting.
        debug_assert!(previous.is_none(), "nested SchedulerTaskRunner tasks");
        Self { previous }
    }
}

impl Drop for RunningGuard {
    fn drop(&mut self) {
        CURRENT_SEQUENCE_ID.with(|current| current.set(self.previous));
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // The data is only an option and a weak pointer, so a panic while the
    // lock was held does not leave it in a state that needs a fix.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SchedulerTaskRunner {
    /// Constructs a runner that runs tasks on `scheduler`, on the sequence
    /// `sequence_id`. The runner keeps only a weak reference to the scheduler,
    /// so when the scheduler is dropped, posting fails, as after
    /// [`Self::shut_down`].
    pub fn new(scheduler: &Arc<dyn ScheduleTaskSink>, sequence_id: SequenceId) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            scheduler: Mutex::new(Some(Arc::downgrade(scheduler))),
            sequence_id,
            me: me.clone(),
        })
    }

    /// Once this is called, all subsequent tasks are rejected, and the
    /// scheduler is cleared, so that references to this runner may outlive
    /// the scheduler.
    pub fn shut_down(&self) {
        *lock(&self.scheduler) = None;
    }

    /// Runs `task` if the runner is not shut down. The task runs without the
    /// lock held, so that it may call [`Self::shut_down`] or post a task.
    fn run_task(runner: Arc<Self>, task: SendOnceClosure) {
        {
            // Handle the case where the sequence was shut down after this task
            // was posted but before it had a chance to run.
            let scheduler = lock(&runner.scheduler);
            if scheduler.is_none() {
                return;
            }
        }
        let _running = RunningGuard::enter(runner.sequence_id);
        task();
    }

    /// `PostDelayedTask`. Returns false if the runner is shut down, or the
    /// scheduler is gone.
    ///
    /// # Panics
    ///
    /// Panics if `delay` is not zero, as the C++ `CHECK` does.
    pub fn post_delayed_task(
        &self,
        from_here: &Location<'_>,
        task: SendOnceClosure,
        delay: TimeDelta,
    ) -> bool {
        self.post_non_nestable_delayed_task(from_here, task, delay)
    }

    /// `PostNonNestableDelayedTask`. Returns false if the runner is shut down,
    /// or the scheduler is gone.
    ///
    /// # Panics
    ///
    /// Panics if `delay` is not zero, as the C++ `CHECK` does. The check runs
    /// only when the runner still accepts tasks.
    pub fn post_non_nestable_delayed_task(
        &self,
        _from_here: &Location<'_>,
        task: SendOnceClosure,
        delay: TimeDelta,
    ) -> bool {
        let guard = lock(&self.scheduler);
        let Some(scheduler) = guard.as_ref().and_then(Weak::upgrade) else {
            // Shut down, or the scheduler has been dropped.
            return false;
        };
        let Some(runner) = self.me.upgrade() else {
            return false;
        };
        // The C++ CHECK: the scheduler has no delayed tasks.
        assert!(
            delay == TimeDelta::ZERO,
            "SchedulerTaskRunner has no delayed tasks"
        );
        scheduler.schedule_task(
            self.sequence_id,
            Box::new(move || SchedulerTaskRunner::run_task(runner, task)),
        );
        true
    }

    /// `base::TaskRunner::PostTask`: a delayed task with no delay.
    pub fn post_task(&self, from_here: &Location<'_>, task: SendOnceClosure) -> bool {
        self.post_delayed_task(from_here, task, TimeDelta::ZERO)
    }

    /// `base::TaskRunner::PostNonNestableTask`: a non-nestable task with no
    /// delay.
    pub fn post_non_nestable_task(&self, from_here: &Location<'_>, task: SendOnceClosure) -> bool {
        self.post_non_nestable_delayed_task(from_here, task, TimeDelta::ZERO)
    }

    /// `RunsTasksInCurrentSequence`: whether the caller runs inside a task of
    /// this runner's sequence.
    pub fn runs_tasks_in_current_sequence(&self) -> bool {
        CURRENT_SEQUENCE_ID.with(|current| current.get()) == Some(self.sequence_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// A scheduler that keeps the tasks it is given, so that a test can run
    /// them in order, as the scheduler does.
    #[derive(Default)]
    struct FakeScheduler {
        scheduled: Mutex<Vec<(SequenceId, SendOnceClosure)>>,
    }

    impl ScheduleTaskSink for FakeScheduler {
        fn schedule_task(&self, sequence_id: SequenceId, task: SendOnceClosure) {
            lock(&self.scheduled).push((sequence_id, task));
        }
    }

    impl FakeScheduler {
        /// Removes the first scheduled task, runs it, and returns the sequence
        /// it was scheduled on. Returns `None` if no task is scheduled.
        fn run_next(&self) -> Option<SequenceId> {
            // The lock ends before the task runs, so that the task may
            // schedule more tasks.
            let (sequence_id, task) = {
                let mut scheduled = lock(&self.scheduled);
                if scheduled.is_empty() {
                    return None;
                }
                scheduled.remove(0)
            };
            task();
            Some(sequence_id)
        }

        fn count(&self) -> usize {
            lock(&self.scheduled).len()
        }
    }

    fn seq(value: u32) -> SequenceId {
        SequenceId::from_unsafe_value(value)
    }

    /// Creates a runner on `sequence_id`. The returned sink must be kept alive
    /// as long as the runner should accept tasks.
    fn make_runner(
        scheduler: &Arc<FakeScheduler>,
        sequence_id: SequenceId,
    ) -> (Arc<dyn ScheduleTaskSink>, Arc<SchedulerTaskRunner>) {
        let sink: Arc<dyn ScheduleTaskSink> = scheduler.clone();
        let runner = SchedulerTaskRunner::new(&sink, sequence_id);
        (sink, runner)
    }

    #[test]
    fn post_task_schedules_on_the_sequence_and_runs_the_task() {
        let scheduler = Arc::new(FakeScheduler::default());
        let (_sink, runner) = make_runner(&scheduler, seq(7));
        let ran = Arc::new(AtomicBool::new(false));
        let ran_in_task = ran.clone();

        assert!(runner.post_task(
            Location::caller(),
            Box::new(move || ran_in_task.store(true, Ordering::SeqCst)),
        ));

        assert_eq!(scheduler.count(), 1);
        assert!(!ran.load(Ordering::SeqCst));
        assert_eq!(scheduler.run_next(), Some(seq(7)));
        assert!(ran.load(Ordering::SeqCst));
    }

    #[test]
    fn post_after_shut_down_is_rejected() {
        let scheduler = Arc::new(FakeScheduler::default());
        let (_sink, runner) = make_runner(&scheduler, seq(1));
        runner.shut_down();

        assert!(!runner.post_task(Location::caller(), Box::new(|| {})));
        assert!(!runner.post_non_nestable_task(Location::caller(), Box::new(|| {})));
        assert_eq!(scheduler.count(), 0);
    }

    #[test]
    fn task_scheduled_before_shut_down_does_not_run() {
        let scheduler = Arc::new(FakeScheduler::default());
        let (_sink, runner) = make_runner(&scheduler, seq(1));
        let ran = Arc::new(AtomicBool::new(false));
        let ran_in_task = ran.clone();

        assert!(runner.post_task(
            Location::caller(),
            Box::new(move || ran_in_task.store(true, Ordering::SeqCst)),
        ));
        runner.shut_down();

        // The scheduler still runs the closure, but the runner drops the task.
        assert_eq!(scheduler.run_next(), Some(seq(1)));
        assert!(!ran.load(Ordering::SeqCst));
    }

    #[test]
    fn queued_task_runs_after_the_caller_drops_the_runner() {
        // The C++ BindOnce keeps a reference to the refcounted runner, so the
        // queued task still runs when no other reference is left.
        let scheduler = Arc::new(FakeScheduler::default());
        let (_sink, runner) = make_runner(&scheduler, seq(5));
        let ran = Arc::new(AtomicBool::new(false));
        let ran_in_task = ran.clone();
        assert!(runner.post_task(
            Location::caller(),
            Box::new(move || ran_in_task.store(true, Ordering::SeqCst)),
        ));
        drop(runner);

        assert_eq!(scheduler.run_next(), Some(seq(5)));
        assert!(ran.load(Ordering::SeqCst));
    }

    #[test]
    fn post_fails_when_the_scheduler_is_gone() {
        let scheduler = Arc::new(FakeScheduler::default());
        let (sink, runner) = make_runner(&scheduler, seq(1));
        drop(sink);
        drop(scheduler);

        assert!(!runner.post_task(Location::caller(), Box::new(|| {})));
    }

    #[test]
    #[should_panic(expected = "no delayed tasks")]
    fn delayed_task_is_a_check_failure() {
        let scheduler = Arc::new(FakeScheduler::default());
        let (_sink, runner) = make_runner(&scheduler, seq(1));
        runner.post_delayed_task(
            Location::caller(),
            Box::new(|| {}),
            TimeDelta::from_millis(1),
        );
    }

    #[test]
    fn zero_delay_post_is_accepted() {
        let scheduler = Arc::new(FakeScheduler::default());
        let (_sink, runner) = make_runner(&scheduler, seq(1));

        assert!(runner.post_delayed_task(Location::caller(), Box::new(|| {}), TimeDelta::ZERO,));
        assert_eq!(scheduler.count(), 1);
    }

    #[test]
    fn runs_tasks_in_current_sequence_is_true_only_inside_a_task_of_the_sequence() {
        let scheduler = Arc::new(FakeScheduler::default());
        let (_sink, runner) = make_runner(&scheduler, seq(3));
        let (_other_sink, other) = make_runner(&scheduler, seq(4));
        let observed = Arc::new(Mutex::new(Vec::new()));

        assert!(!runner.runs_tasks_in_current_sequence());

        let inside_runner = runner.clone();
        let inside_other = other.clone();
        let observed_in_task = observed.clone();
        assert!(runner.post_task(
            Location::caller(),
            Box::new(move || {
                let mut out = lock(&observed_in_task);
                out.push(inside_runner.runs_tasks_in_current_sequence());
                out.push(inside_other.runs_tasks_in_current_sequence());
            }),
        ));
        assert_eq!(scheduler.run_next(), Some(seq(3)));

        assert_eq!(*lock(&observed), vec![true, false]);
        // The flag is reset when the task returns.
        assert!(!runner.runs_tasks_in_current_sequence());
    }

    #[test]
    fn task_can_shut_down_its_runner_without_deadlock() {
        let scheduler = Arc::new(FakeScheduler::default());
        let (_sink, runner) = make_runner(&scheduler, seq(1));
        let inside = runner.clone();
        assert!(runner.post_task(Location::caller(), Box::new(move || inside.shut_down()),));

        assert_eq!(scheduler.run_next(), Some(seq(1)));
        assert!(!runner.post_task(Location::caller(), Box::new(|| {})));
    }

    #[test]
    fn task_can_post_a_new_task() {
        let scheduler = Arc::new(FakeScheduler::default());
        let (_sink, runner) = make_runner(&scheduler, seq(2));
        let ran = Arc::new(AtomicUsize::new(0));
        let inside = runner.clone();
        let ran_outer = ran.clone();
        assert!(runner.post_task(
            Location::caller(),
            Box::new(move || {
                ran_outer.fetch_add(1, Ordering::SeqCst);
                let ran_inner = ran_outer.clone();
                assert!(inside.post_task(
                    Location::caller(),
                    Box::new(move || {
                        ran_inner.fetch_add(10, Ordering::SeqCst);
                    }),
                ));
            }),
        ));

        assert_eq!(scheduler.run_next(), Some(seq(2)));
        assert_eq!(ran.load(Ordering::SeqCst), 1);
        assert_eq!(scheduler.run_next(), Some(seq(2)));
        assert_eq!(ran.load(Ordering::SeqCst), 11);
    }
}
