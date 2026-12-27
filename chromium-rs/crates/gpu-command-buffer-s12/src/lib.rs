// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the scheduler files of Chromium's
//! `gpu/command_buffer/service` in this slice.
//!
//! ## State
//!
//! This crate has not been accepted, because the GPU scheduler and its 22 C++
//! tests are not ported.
//!
//! ## Files ported
//!
//! - `gpu/command_buffer/service/scheduler_task_runner.h` and `.cc`:
//!   [`scheduler_task_runner`]. The class is complete. It needs the scheduler
//!   only through the trait [`scheduler_task_runner::ScheduleTaskSink`].
//!
//! ## Not ported
//!
//! - `gpu/command_buffer/service/scheduler.h` and `.cc` (`gpu::Scheduler` and
//!   `gpu::SchedulerImpl`). `SchedulerImpl::Sequence` overrides four virtual
//!   methods of `TaskGraph::Sequence`: `BeginTask`, `FinishTask`,
//!   `ContinueTask` and `OnFrontTaskUnblocked`. `TaskGraph` calls the last one
//!   from inside its own wait handling. In `gpu-command-buffer-s11`,
//!   `task_graph.rs` exists, but its `Sequence` has no overridable hooks:
//!   `on_front_task_unblocked` is an empty inherent method that `TaskGraph`
//!   calls directly. So the scheduler cannot receive those calls without a
//!   change in `gpu-command-buffer-s11`, which this crate does not make.
//!   `Scheduler::Task`, `Scheduler::ScopedSetSequencePriority` and the
//!   `SchedulerImpl` priority queue are members of the same unported class,
//!   or are declared in the same two files, so they are not ported here
//!   either.
//! - `gpu/command_buffer/service/scheduler_unittest.cc`: none of its 22
//!   `TEST_P`s is ported. They are listed under "Tests not ported" below.
//!
//! ## Tests not ported
//!
//! - `gpu/command_buffer/service/scheduler_unittest.cc`, all 22 `TEST_P`s.
//!   Each one builds its scheduler with `Scheduler::Create`, which returns a
//!   `SchedulerImpl` (see "Not ported"). Their names:
//!   - `SchedulerTest` (10): `ScheduledTasksRunInOrder`,
//!     `ScheduledTasksRunAfterReporting`, `ContinuedTasksRunFirst`,
//!     `RecordsSchedulerHistograms`, `ShouldNotYieldWhenNoTasksToRun`,
//!     `ReleaseSequenceShouldYield`,
//!     `ShouldYieldIsValidWhenSequenceReleaseIsPending`,
//!     `ReentrantEnableSequenceShouldNotDeadlock`, `CanSetSequencePriority`,
//!     `StreamPriorities`.
//!   - `SchedulerTaskRunOrderTest` (10): `SequencesRunInPriorityOrder`,
//!     `SequencesOfSamePriorityRunInOrder`, `SequenceWaitsForFence`,
//!     `SequenceWaitsForFenceExternal`,
//!     `WaitOrderNumSmallerThanReleaseOrderNum`,
//!     `SchedulingQueueContainsBlockedSequences`,
//!     `ReleaseSequenceHasPriorityOfWaiter`,
//!     `ReleaseSequenceRevertsToDefaultPriority`,
//!     `ReleaseSequenceCircularRelease`, `WaitOnSelfShouldNotBlockSequence`.
//!   - `SchedulerGraphValidationTest` (2): `ValidationWaitWithoutRelease`,
//!     `ValidationCircularWaits`.
//!     They also use a `SingleThreadTaskEnvironment` with mock time.
//! - `scheduler_task_runner.cc` has no unit test in the C++ slice. The tests
//!   in [`scheduler_task_runner`] are written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - The C++ `raw_ptr<Scheduler>` is a `Weak` reference, and
//!   [`scheduler_task_runner::SchedulerTaskRunner::new`] takes an `Arc`. When
//!   the scheduler has been dropped, posting returns `false`, as it does after
//!   `ShutDown()`.
//! - A posted task holds a strong reference to its runner, as the C++
//!   `BindOnce` does for `this`. The task runs even when the caller has
//!   dropped every other reference to the runner.
//! - The C++ `ShutDown()` clears the scheduler under the lock. Here the same
//!   happens, and the runner also drops the weak reference.
//! - `current_task_runner` is a thread-local sequence ID, not a pointer to the
//!   runner. The C++ only reads the sequence ID through it. The C++ reset
//!   restores the previous value, as `base::AutoReset` does. The
//!   `DCHECK_EQ` of `AutoReset`, which checks that the previous value is
//!   `nullptr`, is a `debug_assert!` here.
//! - The task runs on the thread that the scheduler uses to run the sequence,
//!   with the lock released before the task runs. The posted closure is not
//!   `Send`, so the runner is used on one thread only.
//! - The C++ `CHECK(delay.is_zero())` is an `assert!` with a `# Panics`
//!   section in the method that makes the check.

pub mod scheduler_task_runner;
