// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/scheduled_executor.{h,cc}`.
//!
//! The executor runs runnables after a delay, on the timer that the caller
//! supplies as a [`TimerTaskRunner`]. A runnable can be cancelled through the
//! [`Cancelable`] that `schedule` returns, from any thread. Dropping the
//! executor runs the runnables that are still pending, at once.
//!
//! Differences from the C++:
//! - The C++ `base::UnguessableToken` ids are replaced by a counter. The id
//!   only has to be unique within one `Core`, which a counter is.
//! - `base::ScopedAllowBaseSyncPrimitives` is a scheduling hint and is not
//!   ported.
//! - `scoped_refptr<base::SequencedTaskRunner>` is the [`TimerTaskRunner`]
//!   trait. The timer runs its tasks on the thread that drives it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use chromium_base::time::TimeDelta;

/// `api::ScheduledExecutor::Runnable`.
pub type Runnable = Box<dyn FnOnce() + Send + 'static>;

/// `api::Cancelable`: a scheduled runnable that can be cancelled.
pub trait Cancelable: Send + Sync {
    /// Cancels the runnable. Returns true if it was still pending, and so will
    /// not run. Returns false if it has run, is running, or was cancelled.
    fn cancel(&self) -> bool;
}

/// The timer of the executor: `base::SequencedTaskRunner::PostDelayedTask`.
pub trait TimerTaskRunner: Send + Sync {
    /// Posts `task` to run after `delay`. The timer runs it on its own thread.
    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce() + Send + 'static>);
}

/// `ScheduledExecutor::Core`: the state that the cancellations and the timer
/// tasks share. It is kept alive by the executor and by every pending task.
pub struct Core {
    timer_task_runner: Arc<dyn TimerTaskRunner>,
    state: Mutex<CoreState>,
}

#[derive(Default)]
struct CoreState {
    is_shut_down: bool,
    next_id: u64,
    id_to_task_map: BTreeMap<u64, Runnable>,
}

fn lock_state(state: &Mutex<CoreState>) -> MutexGuard<'_, CoreState> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `CancelableTask`: the handle that `Schedule` returns. A default handle has no
/// core, and cancelling it returns false.
struct CancelableTask {
    core: Option<Arc<Core>>,
    id: u64,
}

impl Cancelable for CancelableTask {
    fn cancel(&self) -> bool {
        match &self.core {
            None => false,
            Some(core) => core.cancel_task(self.id),
        }
    }
}

impl Core {
    /// `Core(timer_task_runner)`.
    pub fn new(timer_task_runner: Arc<dyn TimerTaskRunner>) -> Arc<Self> {
        Arc::new(Self {
            timer_task_runner,
            state: Mutex::new(CoreState::default()),
        })
    }

    /// `Core::Schedule`. A shut down core returns a handle that cannot cancel.
    pub fn schedule(
        self: &Arc<Self>,
        runnable: Runnable,
        duration: TimeDelta,
    ) -> Arc<dyn Cancelable> {
        let id = {
            let mut state = lock_state(&self.state);
            if state.is_shut_down {
                return Arc::new(CancelableTask { core: None, id: 0 });
            }
            state.next_id += 1;
            let id = state.next_id;
            state.id_to_task_map.insert(id, runnable);
            id
        };

        // A duration that is not positive runs the task as soon as the timer runs.
        let delay = if duration.in_micros() > 0 {
            duration
        } else {
            TimeDelta::default()
        };
        let core = Arc::clone(self);
        self.timer_task_runner
            .post_delayed_task(delay, Box::new(move || core.run_task(id)));
        Arc::new(CancelableTask {
            core: Some(Arc::clone(self)),
            id,
        })
    }

    /// `Core::Shutdown`: later calls to `schedule` return a handle that cannot
    /// cancel, and the pending runnables still run.
    pub fn shutdown(&self) {
        lock_state(&self.state).is_shut_down = true;
    }

    /// `Core::ShutdownAndRunPendingTasks`: shuts down, and runs every pending
    /// runnable now. The order does not matter.
    pub fn shutdown_and_run_pending_tasks(&self) {
        let pending_tasks = {
            let mut state = lock_state(&self.state);
            state.is_shut_down = true;
            std::mem::take(&mut state.id_to_task_map)
        };
        for (_, runnable) in pending_tasks {
            runnable();
        }
    }

    /// `Core::CancelTask`. The runnable is taken out under the lock, and dropped
    /// outside it. The timer task that was posted stays, and does nothing.
    pub fn cancel_task(&self, id: u64) -> bool {
        let runnable = lock_state(&self.state).id_to_task_map.remove(&id);
        // Dropping the runnable outside the lock can run its captured state.
        runnable.is_some()
    }

    /// `Core::RunTask`: runs the runnable with `id`, if it is still pending.
    fn run_task(&self, id: u64) {
        let runnable = lock_state(&self.state).id_to_task_map.remove(&id);
        if let Some(runnable) = runnable {
            runnable();
        }
    }

    /// The number of pending runnables. Tests read it.
    pub fn pending_count(&self) -> usize {
        lock_state(&self.state).id_to_task_map.len()
    }
}

/// `nearby::chrome::ScheduledExecutor`.
pub struct ScheduledExecutor {
    core: Arc<Core>,
}

impl ScheduledExecutor {
    /// `ScheduledExecutor(timer_task_runner)`.
    pub fn new(timer_task_runner: Arc<dyn TimerTaskRunner>) -> Self {
        Self {
            core: Core::new(timer_task_runner),
        }
    }

    /// `Schedule(runnable, duration)`.
    pub fn schedule(&self, runnable: Runnable, duration: TimeDelta) -> Arc<dyn Cancelable> {
        self.core.schedule(runnable, duration)
    }

    /// `Execute(runnable)`: schedules with no delay.
    pub fn execute(&self, runnable: Runnable) {
        self.schedule(runnable, TimeDelta::default());
    }

    /// `Shutdown()`.
    pub fn shutdown(&self) {
        self.core.shutdown();
    }
}

impl Drop for ScheduledExecutor {
    /// `~ScheduledExecutor`: the pending runnables run now.
    fn drop(&mut self) {
        self.core.shutdown_and_run_pending_tasks();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, VecDeque};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::thread;

    /// A timer that runs its tasks when the test drives it, as the mock time of
    /// the C++ task environment does.
    #[derive(Default)]
    struct FakeTimer {
        state: Mutex<FakeTimerState>,
    }

    #[derive(Default)]
    struct FakeTimerState {
        now: TimeDelta,
        tasks: VecDeque<(TimeDelta, Box<dyn FnOnce() + Send + 'static>)>,
    }

    impl TimerTaskRunner for FakeTimer {
        fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce() + Send + 'static>) {
            let mut state = lock_state_fake(&self.state);
            let due = state.now + delay;
            // Keep the tasks sorted by due time. Equal times keep their order.
            let position = state
                .tasks
                .iter()
                .position(|(existing, _)| *existing > due)
                .unwrap_or(state.tasks.len());
            state.tasks.insert(position, (due, task));
        }
    }

    fn lock_state_fake(state: &Mutex<FakeTimerState>) -> MutexGuard<'_, FakeTimerState> {
        state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    impl FakeTimer {
        /// `FastForwardBy(delta)`: runs the tasks that are due, in order, and
        /// moves the time forward.
        fn fast_forward_by(&self, delta: TimeDelta) {
            let target = lock_state_fake(&self.state).now + delta;
            loop {
                let next = {
                    let mut state = lock_state_fake(&self.state);
                    let is_due = state.tasks.front().is_some_and(|(due, _)| *due <= target);
                    if is_due {
                        state.tasks.pop_front().map(|(due, task)| {
                            if due > state.now {
                                state.now = due;
                            }
                            task
                        })
                    } else {
                        None
                    }
                };
                match next {
                    Some(task) => task(),
                    None => break,
                }
            }
            let mut state = lock_state_fake(&self.state);
            if target > state.now {
                state.now = target;
            }
        }

        fn pending(&self) -> usize {
            lock_state_fake(&self.state).tasks.len()
        }
    }

    /// The fixture: a timer, an executor on it, and the ids that ran.
    struct Fixture {
        timer: Arc<FakeTimer>,
        executor: Option<ScheduledExecutor>,
        ran: Arc<Mutex<BTreeSet<u64>>>,
        next_id: u64,
    }

    impl Fixture {
        fn new() -> Self {
            let timer = Arc::new(FakeTimer::default());
            let executor = ScheduledExecutor::new(timer.clone());
            Self {
                timer,
                executor: Some(executor),
                ran: Arc::new(Mutex::new(BTreeSet::new())),
                next_id: 0,
            }
        }

        fn executor(&self) -> &ScheduledExecutor {
            self.executor
                .as_ref()
                .expect("the executor is alive until destroy_executor")
        }

        fn new_id(&mut self) -> u64 {
            self.next_id += 1;
            self.next_id
        }

        /// `PostRunnableWithIdAndDelay`: the runnable adds its id to the set.
        fn post(&mut self, id: u64, delay: TimeDelta) -> Arc<dyn Cancelable> {
            let ran = Arc::clone(&self.ran);
            let runnable: Runnable = Box::new(move || {
                ran.lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .insert(id);
            });
            self.executor().schedule(runnable, delay)
        }

        fn post_new(&mut self, delay: TimeDelta) -> (u64, Arc<dyn Cancelable>) {
            let id = self.new_id();
            (id, self.post(id, delay))
        }

        fn ran_count(&self) -> usize {
            self.ran
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .len()
        }

        fn ran_contains(&self, id: u64) -> bool {
            self.ran
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .contains(&id)
        }

        fn fast_forward(&self, delta: TimeDelta) {
            self.timer.fast_forward_by(delta);
        }

        /// The C++ `reset()` of the executor, which runs the pending runnables.
        fn destroy_executor(&mut self) {
            self.executor = None;
        }
    }

    fn minutes(n: i64) -> TimeDelta {
        TimeDelta::from_micros(n * 60 * 1_000_000)
    }

    fn millis(n: i64) -> TimeDelta {
        TimeDelta::from_micros(n * 1_000)
    }

    const DEFAULT_DELAY_MINUTES: i64 = 10;

    #[test]
    fn single_task_executes() {
        let mut fixture = Fixture::new();
        let (id, _) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES));
        assert_eq!(fixture.ran_count(), 1);
        assert!(fixture.ran_contains(id));
    }

    #[test]
    fn staggered_tasks_execute() {
        let mut fixture = Fixture::new();
        let (id_1, _) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        let (id_2, _) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES * 2));
        // Only the first scheduled task should run at first.
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES));
        assert_eq!(fixture.ran_count(), 1);
        assert!(fixture.ran_contains(id_1));
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES));
        assert_eq!(fixture.ran_count(), 2);
        assert!(fixture.ran_contains(id_2));
    }

    #[test]
    fn single_task_cancels() {
        let mut fixture = Fixture::new();
        let (_, cancelable) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        assert!(cancelable.cancel());
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES * 2));
        assert_eq!(fixture.ran_count(), 0);
    }

    #[test]
    fn first_task_cancels_and_second_task_executes() {
        let mut fixture = Fixture::new();
        let (_, cancelable_1) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES * 2));
        let (id_2, _) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES * 3));
        assert!(cancelable_1.cancel());
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES * 2));
        assert_eq!(fixture.ran_count(), 0);
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES * 2));
        assert_eq!(fixture.ran_count(), 1);
        assert!(fixture.ran_contains(id_2));
    }

    #[test]
    fn fail_to_cancel_after_run() {
        let mut fixture = Fixture::new();
        let (_, cancelable) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES * 2));
        assert!(!cancelable.cancel());
    }

    #[test]
    fn fail_to_run_after_cancel() {
        let mut fixture = Fixture::new();
        let (_, cancelable) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        assert!(cancelable.cancel());
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES * 2));
        assert_eq!(fixture.ran_count(), 0);
    }

    #[test]
    fn fail_to_cancel_after_cancel() {
        let mut fixture = Fixture::new();
        let (_, cancelable) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        // The first call cancels. Later calls return false, because the runnable
        // has been removed.
        assert!(cancelable.cancel());
        assert!(!cancelable.cancel());
        assert!(!cancelable.cancel());
    }

    #[test]
    fn fail_to_cancel_after_executor_is_destroyed() {
        let mut fixture = Fixture::new();
        let (_, cancelable) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        fixture.destroy_executor();
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES * 2));
        assert!(!cancelable.cancel());
    }

    #[test]
    fn fail_to_schedule_after_shutdown() {
        let mut fixture = Fixture::new();
        fixture.executor().shutdown();
        let _ = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES * 2));
        assert_eq!(fixture.ran_count(), 0);
    }

    #[test]
    fn fail_to_cancel_after_shutdown() {
        let mut fixture = Fixture::new();
        fixture.executor().shutdown();
        let (_, cancelable) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES * 2));
        assert!(!cancelable.cancel());
    }

    #[test]
    fn shutdown_allows_existing_task_to_complete() {
        let mut fixture = Fixture::new();
        let (id, _) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        fixture.executor().shutdown();
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES * 2));
        assert_eq!(fixture.ran_count(), 1);
        assert!(fixture.ran_contains(id));
    }

    #[test]
    fn destroy_allows_existing_task_to_complete_immediately() {
        let mut fixture = Fixture::new();
        let (id, _) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        fixture.destroy_executor();
        assert_eq!(fixture.ran_count(), 1);
        assert!(fixture.ran_contains(id));
    }

    #[test]
    fn cancel_from_different_thread() {
        let mut fixture = Fixture::new();
        let (_, cancelable) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        let cancelled = thread::spawn(move || cancelable.cancel())
            .join()
            .unwrap_or(false);
        assert!(cancelled);
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES * 2));
        assert_eq!(fixture.ran_count(), 0);
    }

    #[test]
    fn concurrent_cancel_from_multiple_threads() {
        let mut fixture = Fixture::new();
        let (_, cancelable) = fixture.post_new(minutes(DEFAULT_DELAY_MINUTES));
        const NUM_TASKS: usize = 4;
        let success_count = Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..NUM_TASKS)
            .map(|_| {
                let cancelable = Arc::clone(&cancelable);
                let success_count = Arc::clone(&success_count);
                thread::spawn(move || {
                    if cancelable.cancel() {
                        success_count.fetch_add(1, Ordering::SeqCst);
                    }
                })
            })
            .collect();
        for handle in threads {
            let _ = handle.join();
        }
        assert_eq!(success_count.load(Ordering::SeqCst), 1);
        fixture.fast_forward(minutes(DEFAULT_DELAY_MINUTES * 2));
        assert_eq!(fixture.ran_count(), 0);
    }

    #[test]
    fn concurrent_cancel_during_destruction() {
        for _ in 0..50 {
            let timer = Arc::new(FakeTimer::default());
            let executor = ScheduledExecutor::new(timer.clone());
            let (go_tx, go_rx) = mpsc::channel::<()>();
            let cancelable = executor.schedule(
                Box::new(move || {
                    let _ = go_tx.send(());
                }),
                TimeDelta::from_micros(3_600 * 1_000_000),
            );
            let (done_tx, done_rx) = mpsc::channel::<()>();
            let canceller = thread::spawn(move || {
                let _ = go_rx.recv();
                cancelable.cancel();
                let _ = done_tx.send(());
            });
            // Destroying the executor runs the runnable, which lets the other
            // thread cancel.
            drop(executor);
            let _ = done_rx.recv();
            let _ = canceller.join();
        }
    }

    #[test]
    fn cancel_while_task_is_running_returns_false() {
        let timer = Arc::new(FakeTimer::default());
        let executor = ScheduledExecutor::new(timer.clone());
        let (started_tx, started_rx) = mpsc::channel::<()>();
        let (finish_tx, finish_rx) = mpsc::channel::<()>();
        let cancelable = executor.schedule(
            Box::new(move || {
                let _ = started_tx.send(());
                let _ = finish_rx.recv();
            }),
            TimeDelta::default(),
        );
        let (result_tx, result_rx) = mpsc::channel::<bool>();
        let canceller = thread::spawn(move || {
            let _ = started_rx.recv();
            let result = cancelable.cancel();
            let _ = finish_tx.send(());
            let _ = result_tx.send(result);
        });
        // The task runs here, on the timer's thread, and waits for the canceller.
        timer.fast_forward_by(TimeDelta::default());
        let _ = canceller.join();
        assert_eq!(result_rx.recv().ok(), Some(false));
    }

    #[test]
    fn multiple_pending_tasks_with_mixed_cancellation() {
        let mut fixture = Fixture::new();
        const NUM_TASKS: usize = 20;
        let mut cancelables = Vec::new();
        let mut ids = Vec::new();
        for i in 0..NUM_TASKS {
            let id = fixture.new_id();
            ids.push(id);
            cancelables.push(fixture.post(id, millis(100 * (i as i64 + 1))));
        }
        // Cancel even-indexed tasks.
        for i in (0..NUM_TASKS).step_by(2) {
            assert!(cancelables[i].cancel());
        }
        fixture.fast_forward(millis(100 * (NUM_TASKS as i64 + 1)));
        // Exactly half of the tasks, the odd-indexed ones, should have executed.
        assert_eq!(fixture.ran_count(), NUM_TASKS / 2);
        for i in (1..NUM_TASKS).step_by(2) {
            assert!(fixture.ran_contains(ids[i]));
            assert!(!cancelables[i].cancel());
        }
    }

    #[test]
    fn concurrent_cancel_of_multiple_tasks() {
        let fixture = Fixture::new();
        const NUM_TASKS: usize = 100;
        let cancelables: Vec<Arc<dyn Cancelable>> = (0..NUM_TASKS)
            .map(|_| fixture.executor().schedule(Box::new(|| {}), minutes(10)))
            .collect();
        let threads: Vec<_> = cancelables
            .into_iter()
            .map(|cancelable| {
                thread::spawn(move || {
                    cancelable.cancel();
                })
            })
            .collect();
        for handle in threads {
            let _ = handle.join();
        }
        assert_eq!(fixture.executor().core.pending_count(), 0);
    }

    #[test]
    fn execute_runs_immediately() {
        let fixture = Fixture::new();
        let executed = Arc::new(AtomicUsize::new(0));
        let flag = Arc::clone(&executed);
        fixture.executor().execute(Box::new(move || {
            flag.store(1, Ordering::SeqCst);
        }));
        fixture.timer.fast_forward_by(TimeDelta::default());
        assert_eq!(executed.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn negative_duration_runs_immediately() {
        let fixture = Fixture::new();
        let executed = Arc::new(AtomicUsize::new(0));
        let flag = Arc::clone(&executed);
        fixture.executor().schedule(
            Box::new(move || {
                flag.store(1, Ordering::SeqCst);
            }),
            TimeDelta::from_micros(-5_000_000),
        );
        fixture.timer.fast_forward_by(TimeDelta::default());
        assert_eq!(executed.load(Ordering::SeqCst), 1);
        assert_eq!(fixture.timer.pending(), 0);
    }
}
