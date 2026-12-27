// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the scheduler files of Chromium's
//! `gpu/command_buffer/service` in this slice.
//!
//! ## State
//!
//! This crate has not been accepted, because the scheduler cannot give out a
//! task runner yet, because its task graph needs tasks that can move between
//! threads.
//!
//! ## Files ported
//!
//! - `gpu/command_buffer/service/scheduler_task_runner.h` and `.cc`:
//!   [`scheduler_task_runner`]. The class is complete. It needs the scheduler
//!   only through the trait [`scheduler_task_runner::ScheduleTaskSink`].
//! - `gpu/command_buffer/service/scheduler.h` and `.cc` (`gpu::Scheduler` and
//!   `gpu::SchedulerImpl`): [`scheduler`]. The two C++ classes are one type,
//!   [`scheduler::Scheduler`], with [`scheduler::SchedulerImpl`] as an alias.
//!   The run loop, the priority-ordered search for the next task, the sequence
//!   enable and priority calls, the wait sequences and the histograms are
//!   ported. The task graph and the sync point manager come from
//!   `gpu-command-buffer-s11`, and the sequence hooks there are used.
//!
//! ## Not ported
//!
//! - `gpu/command_buffer/service/scheduler.cc` `GetSchedulerTraceTrack` and
//!   `SchedulingState::WriteIntoTrace`: the perfetto trace track and the trace
//!   arguments. They are left out. `GetTaskFlowId` is ported as
//!   [`scheduler::get_task_flow_id`], but the trace events that use it are not.
//! - `SchedulerImpl::GetTaskRunner`, and the link of
//!   [`scheduler_task_runner::SchedulerTaskRunner`] to the scheduler through
//!   [`scheduler_task_runner::ScheduleTaskSink`]. The C++ posts a `OnceClosure`
//!   that is not `Send`, and the task graph needs `Send` closures. Changing
//!   `scheduler_task_runner::OnceClosure` to `Send` would break
//!   `services-device-s4`, which posts closures that hold `Rc`s.
//! - `total_blocked_time_` and its `blocked_time` are not kept. The C++ never
//!   sets `blocked_time`, so the total is always zero.
//! - `SchedulerImpl::Sequence::UpdateRunningPriority`, `BeginTask` and
//!   `FinishTask` are not separate functions here: their code is inline in
//!   [`scheduler::Scheduler::try_schedule_sequence`] and
//!   [`scheduler::Scheduler::execute_sequence`].
//!
//! ## Tests ported
//!
//! - `gpu/command_buffer/service/scheduler_unittest.cc`: all 22 `TEST_P`s, as
//!   `#[test]`s with the same names in snake case, each run once for every
//!   value of the graph validation feature that the C++ instantiates.
//!   `SchedulerGraphValidationTest` runs with validation on only.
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
//!
//!   The C++ runs on `SingleThreadTaskEnvironment` with mock time. The test
//!   module has a mock queue and clock: a run loop that moves the clock to the
//!   next delayed task, the one-shot timers of the task graph, and the UMA
//!   histogram counts.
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
//! - `Scheduler::create` records no UMA histograms, because `chromium-base` has
//!   no histogram recording. [`scheduler::Scheduler::with_clock_and_histograms`]
//!   takes a [`scheduler::SchedulerHistograms`] that records them. The time
//!   histograms use the C++ buckets: 10 microseconds to 30 seconds, 100 buckets.
//! - The C++ `~Scheduler` `DCHECK` is a `debug_assert!` in `Drop`.

pub mod scheduler;
pub mod scheduler_task_runner;
#[cfg(test)]
mod scheduler_unittest;
