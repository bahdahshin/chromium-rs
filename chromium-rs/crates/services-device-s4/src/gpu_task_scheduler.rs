// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/gpu_task_scheduler.{h,cc}`.
//!
//! `gpu::Scheduler` is not ported in a crate yet. The calls that the C++ makes
//! on it are the trait [`Scheduler`], which the GPU scheduler implements. The
//! `base::SingleThreadTaskRunner` is the trait [`SingleThreadTaskRunner`].

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;
use gpu_command_buffer_client_s1::sync_token::{CommandBufferId, SyncToken};
use gpu_command_buffer_s12::scheduler_task_runner::{OnceClosure, SequencedTaskRunner};
use gpu_command_buffer_s2::sequence_id::SequenceId;
use gpu_command_buffer_s3::scheduling_priority::SchedulingPriority;

/// `base::SingleThreadTaskRunner`: the part that `GpuTaskScheduler` calls.
pub trait SingleThreadTaskRunner: SequencedTaskRunner {
    /// `BelongsToCurrentThread`.
    fn belongs_to_current_thread(&self) -> bool;
}

/// `gpu::Scheduler::Task`: a task of a sequence, with the sync tokens that it
/// waits for and the one that it releases.
pub struct Task {
    pub sequence_id: SequenceId,
    pub closure: OnceClosure,
    pub fences: Vec<SyncToken>,
    pub release: SyncToken,
}

/// The calls of `gpu::Scheduler` that `GpuTaskScheduler` makes.
pub trait Scheduler {
    /// `CreateSequence(priority, owning task runner, namespace, command buffer)`.
    fn create_sequence(
        &self,
        priority: SchedulingPriority,
        owning_task_runner: Rc<dyn SingleThreadTaskRunner>,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> SequenceId;

    /// `GetTaskRunner(sequence_id)`.
    fn get_task_runner(&self, sequence_id: SequenceId) -> Rc<dyn SequencedTaskRunner>;

    /// `DestroySequence(sequence_id)`.
    fn destroy_sequence(&self, sequence_id: SequenceId);

    /// `ScheduleTask(task)`.
    fn schedule_task(&self, task: Task);
}

/// The null sequence ID, `gpu::SequenceId()`. `base::IdTypeU32` is null at 0.
fn null_sequence_id() -> SequenceId {
    SequenceId::from_unsafe_value(0)
}

/// `GpuTaskScheduler`: owns and provides task scheduling for a `gpu::Sequence`
/// on `owning_task_runner`.
pub struct GpuTaskScheduler<'s> {
    scheduler: &'s dyn Scheduler,
    command_buffer_id: CommandBufferId,
    namespace_id: CommandBufferNamespace,
    owning_task_runner: Rc<dyn SingleThreadTaskRunner>,
    sequence_id: Cell<SequenceId>,
    scheduler_task_runner: RefCell<Option<Rc<dyn SequencedTaskRunner>>>,
    /// The WeakPtr target of the C++ `weak_factory_`. Replacing it, or dropping
    /// it, invalidates every weak pointer taken from it.
    alive: RefCell<Rc<()>>,
}

impl<'s> GpuTaskScheduler<'s> {
    /// `GpuTaskScheduler(scheduler, command_buffer_id, namespace_id,
    /// owning_task_runner)`.
    pub fn new(
        scheduler: &'s dyn Scheduler,
        command_buffer_id: CommandBufferId,
        namespace_id: CommandBufferNamespace,
        owning_task_runner: Rc<dyn SingleThreadTaskRunner>,
    ) -> Self {
        // The C++ detaches the sequence checker here, so that it binds to
        // `owning_task_runner_` when the sequence is initialized. Rust has no
        // sequence checker: the object is used on one thread by its `Rc` and
        // `RefCell` types.
        Self {
            scheduler,
            command_buffer_id,
            namespace_id,
            owning_task_runner,
            sequence_id: Cell::new(null_sequence_id()),
            scheduler_task_runner: RefCell::new(None),
            alive: RefCell::new(Rc::new(())),
        }
    }

    /// `GetTaskRunner`: a `SequencedTaskRunner` that runs Mojo messages in this
    /// GPU sequence. Creates the `gpu::Sequence` on the first call.
    ///
    /// The C++ returns a reference to the member, which is null before the
    /// first call. The Rust returns a clone of the runner, which exists after
    /// the call.
    pub fn get_task_runner(&self) -> Rc<dyn SequencedTaskRunner> {
        if self.sequence_id.get().get_unsafe_value() == 0 {
            debug_assert!(self.owning_task_runner.belongs_to_current_thread());
            let sequence_id = self.scheduler.create_sequence(
                SchedulingPriority::Normal,
                Rc::clone(&self.owning_task_runner),
                self.namespace_id,
                self.command_buffer_id,
            );
            self.sequence_id.set(sequence_id);
            let runner = self.scheduler.get_task_runner(sequence_id);
            *self.scheduler_task_runner.borrow_mut() = Some(Rc::clone(&runner));
            return runner;
        }
        let cached = self.scheduler_task_runner.borrow().clone();
        match cached {
            Some(runner) => runner,
            // The runner is set with the sequence ID, so this is not reached.
            // It asks the scheduler again, which gives the same runner.
            None => self.scheduler.get_task_runner(self.sequence_id.get()),
        }
    }

    /// `DestroySequence`: destroys the `gpu::Sequence` if it was created. The
    /// scheduler shuts down the runner, which stops new tasks and drops queued
    /// ones.
    pub fn destroy_sequence(&self) {
        let sequence_id = self.sequence_id.get();
        if sequence_id.get_unsafe_value() == 0 {
            return;
        }
        self.scheduler.destroy_sequence(sequence_id);
        self.sequence_id.set(null_sequence_id());
        *self.scheduler_task_runner.borrow_mut() = None;
        // InvalidateWeakPtrs: the old target is dropped, so its weak pointers
        // no longer upgrade.
        *self.alive.borrow_mut() = Rc::new(());
    }

    /// `command_buffer_id`.
    pub fn command_buffer_id(&self) -> CommandBufferId {
        self.command_buffer_id
    }

    /// `namespace_id`.
    pub fn namespace_id(&self) -> CommandBufferNamespace {
        self.namespace_id
    }

    /// `sequence_id`.
    pub fn sequence_id(&self) -> SequenceId {
        self.sequence_id.get()
    }

    /// `ScheduleGpuTask`: schedules `task_closure` in this GPU sequence after
    /// `fences`, and releases `release` when it is completed.
    pub fn schedule_gpu_task(
        &self,
        task_closure: OnceClosure,
        fences: Vec<SyncToken>,
        release: SyncToken,
    ) {
        self.schedule_gpu_task_impl(task_closure, fences, &release);
    }

    /// `ScheduleGpuTaskImpl`.
    ///
    /// # Panics
    ///
    /// Panics if the `gpu::Sequence` has not been created, as the C++ `CHECK`
    /// does.
    fn schedule_gpu_task_impl(
        &self,
        task_closure: OnceClosure,
        fences: Vec<SyncToken>,
        release: &SyncToken,
    ) {
        let sequence_id = self.sequence_id.get();
        assert!(sequence_id.get_unsafe_value() != 0);

        // Tasks are wrapped in a weak pointer check. If the sequence is
        // destroyed, the task is skipped, but the scheduler still signals the
        // sync token, so that nothing waits forever.
        let alive: Weak<()> = Rc::downgrade(&*self.alive.borrow());
        let runnable_task: OnceClosure = Box::new(move || {
            if alive.upgrade().is_some() {
                task_closure();
            }
        });

        self.scheduler.schedule_task(Task {
            sequence_id,
            closure: runnable_task,
            fences,
            release: *release,
        });
    }
}

impl Drop for GpuTaskScheduler<'_> {
    /// `~GpuTaskScheduler`: `DestroySequence()`.
    fn drop(&mut self) {
        self.destroy_sequence();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::panic::Location;
    use std::rc::Rc;

    use chromium_base::time::TimeDelta;
    use gpu_command_buffer_client_s1::sync_token::{CommandBufferId, SyncToken};
    use gpu_command_buffer_s12::scheduler_task_runner::{OnceClosure, SequencedTaskRunner};
    use gpu_command_buffer_s2::sequence_id::SequenceId;
    use gpu_command_buffer_s3::scheduling_priority::SchedulingPriority;

    use super::{GpuTaskScheduler, Scheduler, SingleThreadTaskRunner, Task};
    use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;

    /// A task runner that accepts every task and never runs it. The tests run
    /// the scheduled closures themselves.
    struct FakeRunner;

    impl SequencedTaskRunner for FakeRunner {
        fn post_delayed_task(
            &self,
            _from_here: &Location<'_>,
            _task: OnceClosure,
            _delay: TimeDelta,
        ) -> bool {
            true
        }

        fn post_non_nestable_delayed_task(
            &self,
            _from_here: &Location<'_>,
            _task: OnceClosure,
            _delay: TimeDelta,
        ) -> bool {
            true
        }

        fn runs_tasks_in_current_sequence(&self) -> bool {
            true
        }
    }

    impl SingleThreadTaskRunner for FakeRunner {
        fn belongs_to_current_thread(&self) -> bool {
            true
        }
    }

    /// A fake `gpu::Scheduler` that records every call.
    #[derive(Default)]
    struct FakeScheduler {
        created: RefCell<Vec<(SchedulingPriority, CommandBufferNamespace, CommandBufferId)>>,
        runner_requests: RefCell<Vec<SequenceId>>,
        destroyed: RefCell<Vec<SequenceId>>,
        tasks: RefCell<Vec<Task>>,
    }

    impl Scheduler for FakeScheduler {
        fn create_sequence(
            &self,
            priority: SchedulingPriority,
            _owning_task_runner: Rc<dyn SingleThreadTaskRunner>,
            namespace_id: CommandBufferNamespace,
            command_buffer_id: CommandBufferId,
        ) -> SequenceId {
            self.created
                .borrow_mut()
                .push((priority, namespace_id, command_buffer_id));
            // The first sequence gets ID 7, the next one 8, and so on.
            let value = 6 + u32::try_from(self.created.borrow().len()).unwrap_or(0);
            SequenceId::from_unsafe_value(value)
        }

        fn get_task_runner(&self, sequence_id: SequenceId) -> Rc<dyn SequencedTaskRunner> {
            self.runner_requests.borrow_mut().push(sequence_id);
            Rc::new(FakeRunner)
        }

        fn destroy_sequence(&self, sequence_id: SequenceId) {
            self.destroyed.borrow_mut().push(sequence_id);
        }

        fn schedule_task(&self, task: Task) {
            self.tasks.borrow_mut().push(task);
        }
    }

    fn token(release_count: u64) -> SyncToken {
        let mut token = SyncToken::default();
        token.set(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(0x10),
            release_count,
        );
        token
    }

    #[test]
    fn sequence_is_created_once() {
        let scheduler = FakeScheduler::default();
        let scheduler_task = GpuTaskScheduler::new(
            &scheduler,
            CommandBufferId::from_unsafe_value(0x10),
            CommandBufferNamespace::GPU_IO,
            Rc::new(FakeRunner),
        );
        assert_eq!(scheduler_task.sequence_id().get_unsafe_value(), 0);

        let _first = scheduler_task.get_task_runner();
        let _second = scheduler_task.get_task_runner();

        let created = scheduler.created.borrow();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].0, SchedulingPriority::Normal);
        assert_eq!(created[0].1, CommandBufferNamespace::GPU_IO);
        assert_eq!(created[0].2, CommandBufferId::from_unsafe_value(0x10));
        // The runner is asked for once, with the new sequence.
        assert_eq!(
            scheduler.runner_requests.borrow().as_slice(),
            &[SequenceId::from_unsafe_value(7)]
        );
        assert_eq!(scheduler_task.sequence_id().get_unsafe_value(), 7);
    }

    #[test]
    fn scheduled_task_runs_while_sequence_is_alive() {
        let scheduler = FakeScheduler::default();
        let scheduler_task = GpuTaskScheduler::new(
            &scheduler,
            CommandBufferId::from_unsafe_value(0x10),
            CommandBufferNamespace::GPU_IO,
            Rc::new(FakeRunner),
        );
        let _runner = scheduler_task.get_task_runner();

        let ran = Rc::new(Cell::new(0));
        let ran_in_task = Rc::clone(&ran);
        let fence = token(3);
        let release = token(4);
        scheduler_task.schedule_gpu_task(
            Box::new(move || ran_in_task.set(ran_in_task.get() + 1)),
            vec![fence],
            release,
        );

        let tasks = scheduler.tasks.borrow_mut().drain(..).collect::<Vec<_>>();
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].sequence_id.get_unsafe_value(), 7);
        assert_eq!(tasks[0].fences, vec![fence]);
        assert_eq!(tasks[0].release, release);
        for task in tasks {
            (task.closure)();
        }
        assert_eq!(ran.get(), 1);
    }

    #[test]
    fn wrapped_task_is_skipped_after_destroy_sequence() {
        let scheduler = FakeScheduler::default();
        let scheduler_task = GpuTaskScheduler::new(
            &scheduler,
            CommandBufferId::from_unsafe_value(0x10),
            CommandBufferNamespace::GPU_IO,
            Rc::new(FakeRunner),
        );
        let _runner = scheduler_task.get_task_runner();

        let ran = Rc::new(Cell::new(0));
        let ran_in_task = Rc::clone(&ran);
        scheduler_task.schedule_gpu_task(
            Box::new(move || ran_in_task.set(ran_in_task.get() + 1)),
            Vec::new(),
            SyncToken::default(),
        );
        // The scheduler still holds the queued task when the sequence is
        // destroyed.
        scheduler_task.destroy_sequence();

        let tasks = scheduler.tasks.borrow_mut().drain(..).collect::<Vec<_>>();
        assert_eq!(tasks.len(), 1);
        for task in tasks {
            (task.closure)();
        }
        assert_eq!(ran.get(), 0);
        assert_eq!(
            scheduler.destroyed.borrow().as_slice(),
            &[SequenceId::from_unsafe_value(7)]
        );
        assert_eq!(scheduler_task.sequence_id().get_unsafe_value(), 0);
    }

    #[test]
    fn destroy_sequence_without_sequence_does_nothing() {
        let scheduler = FakeScheduler::default();
        let scheduler_task = GpuTaskScheduler::new(
            &scheduler,
            CommandBufferId::from_unsafe_value(0x10),
            CommandBufferNamespace::GPU_IO,
            Rc::new(FakeRunner),
        );
        scheduler_task.destroy_sequence();
        assert!(scheduler.destroyed.borrow().is_empty());
        assert!(scheduler.created.borrow().is_empty());
    }

    #[test]
    fn drop_destroys_the_sequence() {
        let scheduler = FakeScheduler::default();
        {
            let scheduler_task = GpuTaskScheduler::new(
                &scheduler,
                CommandBufferId::from_unsafe_value(0x10),
                CommandBufferNamespace::GPU_IO,
                Rc::new(FakeRunner),
            );
            let _runner = scheduler_task.get_task_runner();
            assert!(scheduler.destroyed.borrow().is_empty());
        }
        assert_eq!(
            scheduler.destroyed.borrow().as_slice(),
            &[SequenceId::from_unsafe_value(7)]
        );
    }

    #[test]
    #[should_panic]
    fn schedule_before_the_sequence_is_created_panics() {
        let scheduler = FakeScheduler::default();
        let scheduler_task = GpuTaskScheduler::new(
            &scheduler,
            CommandBufferId::from_unsafe_value(0x10),
            CommandBufferNamespace::GPU_IO,
            Rc::new(FakeRunner),
        );
        scheduler_task.schedule_gpu_task(Box::new(|| {}), Vec::new(), SyncToken::default());
    }
}
