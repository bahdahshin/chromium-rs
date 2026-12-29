// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/retaining_one_shot_timer_holder.h` and `.cc`.
//!
//! A one-shot timer that is kept alive by the holder until it is destroyed.
//! The thread that owns the timer is a task runner, and other threads may ask
//! the holder to reset the timer, so the state is behind mutexes.
//!
//! `base::RetainingOneShotTimer` and the task runner are not in `chromium-base`
//! as threaded types, so they are the traits [`RetainingOneShotTimer`] and
//! [`SingleThreadTaskRunner`], which the caller supplies.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chromium_base::time::{TimeDelta, TimeTicks};

/// `base::SingleThreadTaskRunner`, with the clock that `base::TimeTicks::Now()`
/// reads on that thread.
pub trait SingleThreadTaskRunner: Send + Sync {
    /// `BelongsToCurrentThread()`.
    fn belongs_to_current_thread(&self) -> bool;

    /// `PostTask(FROM_HERE, task)`: runs `task` later on the runner's thread.
    fn post_task(&self, task: Box<dyn FnOnce() + Send>);

    /// `base::TimeTicks::Now()` as seen by the runner.
    fn now_ticks(&self) -> TimeTicks;
}

/// `base::RetainingOneShotTimer`: a one-shot timer that runs its callback once
/// after the delay. It is used only on the task runner's thread.
pub trait RetainingOneShotTimer: Send {
    /// `IsRunning()`.
    fn is_running(&self) -> bool;

    /// `desired_run_time()`: when the timer fires, if it is running.
    fn desired_run_time(&self) -> TimeTicks;

    /// `Reset()`: starts the timer again, to fire after its delay from now.
    fn reset(&mut self);
}

/// Makes the timer that a holder owns. It gets the delay and the callback that
/// the timer runs when it fires, which keeps the holder alive.
pub type TimerFactory =
    Box<dyn FnOnce(TimeDelta, Box<dyn Fn() + Send + Sync>) -> Box<dyn RetainingOneShotTimer>>;

/// Locks a mutex, and goes on if another thread panicked while it was held.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `gpu::RetainingOneShotTimerHolder`.
///
/// `max_delay` and `min_delay` together say how
/// [`RetainingOneShotTimerHolder::reset_timer_if_necessary`] sets up the timer
/// to fire. The `user_task` runs on the task runner each time the timer fires.
///
/// The `user_task` runs while the lock on it is held, so that
/// [`RetainingOneShotTimerHolder::destroy_timer`] does not return while it runs.
/// It must not call `destroy_timer`.
pub struct RetainingOneShotTimerHolder {
    min_delay: TimeDelta,
    task_runner: Arc<dyn SingleThreadTaskRunner>,
    /// `user_task_`: taken out when the timer is destroyed.
    user_task: Mutex<Option<Box<dyn FnMut() + Send>>>,
    /// `timer_`: operated only on the task runner. `None` once destroyed.
    timer: Mutex<Option<Box<dyn RetainingOneShotTimer>>>,
}

impl RetainingOneShotTimerHolder {
    /// `RetainingOneShotTimerHolder(max_delay, min_delay, task_runner,
    /// user_task)`. `make_timer` builds the timer with `max_delay` and the
    /// callback that keeps this holder alive.
    pub fn new(
        max_delay: TimeDelta,
        min_delay: TimeDelta,
        task_runner: Arc<dyn SingleThreadTaskRunner>,
        user_task: Box<dyn FnMut() + Send>,
        make_timer: TimerFactory,
    ) -> Arc<Self> {
        let holder = Arc::new(Self {
            min_delay,
            task_runner,
            user_task: Mutex::new(Some(user_task)),
            timer: Mutex::new(None),
        });
        let retained = Arc::clone(&holder);
        let timer = make_timer(max_delay, Box::new(move || retained.on_timer_fired()));
        *lock(&holder.timer) = Some(timer);
        holder
    }

    /// `ResetTimerIfNecessary()`. If the timer is already running and the time
    /// left is between `max_delay` and `min_delay`, it does nothing. Otherwise
    /// the timer is reset to fire after `max_delay`. Called from any thread.
    pub fn reset_timer_if_necessary(self: &Arc<Self>) {
        if !self.task_runner.belongs_to_current_thread() {
            let this = Arc::clone(self);
            self.task_runner
                .post_task(Box::new(move || this.reset_timer_if_necessary()));
            return;
        }
        let now = self.task_runner.now_ticks();
        let mut timer = lock(&self.timer);
        if let Some(timer) = timer.as_mut() {
            if !timer.is_running() || timer.desired_run_time() - now < self.min_delay {
                timer.reset();
            }
        }
    }

    /// `DestroyTimer()`. Once it returns, the `user_task` will not run again.
    /// It blocks while the `user_task` is running. It must be called to clean
    /// up.
    pub fn destroy_timer(self: &Arc<Self>) {
        // The callback is taken out under the lock and dropped after it, since
        // dropping a callback can run code.
        let user_task = lock(&self.user_task).take();
        drop(user_task);
        if self.task_runner.belongs_to_current_thread() {
            self.destroy_timer_on_task_runner();
            return;
        }
        let this = Arc::clone(self);
        self.task_runner
            .post_task(Box::new(move || this.destroy_timer_on_task_runner()));
    }

    /// `DestroyTimerOnTaskRunner()`.
    fn destroy_timer_on_task_runner(&self) {
        // Dropped after the lock is released, since the timer's callback holds
        // this holder.
        let timer = lock(&self.timer).take();
        drop(timer);
    }

    /// `OnTimerFired()`: runs the `user_task` while holding its lock.
    fn on_timer_fired(&self) {
        let mut user_task = lock(&self.user_task);
        if let Some(task) = user_task.as_mut() {
            task();
        }
    }
}

impl Drop for RetainingOneShotTimerHolder {
    /// `~RetainingOneShotTimerHolder()`: `DestroyTimer()` must have been called.
    ///
    /// # Panics
    ///
    /// Panics if the `user_task` has not been destroyed, as the C++ `CHECK`
    /// does.
    fn drop(&mut self) {
        let user_task = self
            .user_task
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        assert!(user_task.is_none(), "DestroyTimer() was not called");
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Weak;
    use std::thread::{self, ThreadId};

    use super::*;

    /// The clock that the fake runner and its timers share.
    type Clock = Arc<Mutex<TimeTicks>>;

    /// A task runner whose clock moves only when the test advances it. Its
    /// tasks run when the test drains them, on the thread that made it.
    struct FakeRunner {
        main_thread: ThreadId,
        tasks: Mutex<VecDeque<Box<dyn FnOnce() + Send>>>,
        clock: Clock,
        timers: Mutex<Vec<Weak<Mutex<TimerState>>>>,
    }

    struct TimerState {
        delay: TimeDelta,
        desired: Option<TimeTicks>,
        callback: Arc<dyn Fn() + Send + Sync>,
    }

    struct FakeTimer {
        state: Arc<Mutex<TimerState>>,
        clock: Clock,
    }

    impl RetainingOneShotTimer for FakeTimer {
        fn is_running(&self) -> bool {
            lock(&self.state).desired.is_some()
        }
        fn desired_run_time(&self) -> TimeTicks {
            lock(&self.state).desired.unwrap_or_default()
        }
        fn reset(&mut self) {
            let now = *lock(&self.clock);
            let mut state = lock(&self.state);
            state.desired = Some(now + state.delay);
        }
    }

    impl FakeRunner {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                main_thread: thread::current().id(),
                tasks: Mutex::new(VecDeque::new()),
                clock: Arc::new(Mutex::new(TimeTicks::default() + TimeDelta::from_days(1))),
                timers: Mutex::new(Vec::new()),
            })
        }

        /// Runs the posted tasks until there are none.
        fn run_posted_tasks(&self) {
            loop {
                // Taken out before the task runs, since the task may post more.
                let task = lock(&self.tasks).pop_front();
                match task {
                    Some(task) => task(),
                    None => break,
                }
            }
        }

        /// Moves the clock forward, running tasks and firing timers in order of
        /// time, as `TaskEnvironment::FastForwardBy` does.
        fn fast_forward_by(&self, delta: TimeDelta) {
            let target = *lock(&self.clock) + delta;
            loop {
                self.run_posted_tasks();
                // The earliest timer that is due by the target time.
                let mut due: Option<(TimeTicks, Arc<Mutex<TimerState>>)> = None;
                for weak in lock(&self.timers).iter() {
                    let Some(state) = weak.upgrade() else {
                        continue;
                    };
                    let desired = lock(&state).desired;
                    if let Some(desired) = desired.filter(|desired| *desired <= target) {
                        if due.as_ref().is_none_or(|(best, _)| desired < *best) {
                            due = Some((desired, state));
                        }
                    }
                }
                let Some((desired, state)) = due else { break };
                *lock(&self.clock) = desired;
                // The callback runs with no lock held, since it may reset the
                // timer.
                let callback = {
                    let mut state = lock(&state);
                    state.desired = None;
                    Arc::clone(&state.callback)
                };
                callback();
            }
            *lock(&self.clock) = target;
            self.run_posted_tasks();
        }
    }

    impl SingleThreadTaskRunner for FakeRunner {
        fn belongs_to_current_thread(&self) -> bool {
            thread::current().id() == self.main_thread
        }
        fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
            lock(&self.tasks).push_back(task);
        }
        fn now_ticks(&self) -> TimeTicks {
            *lock(&self.clock)
        }
    }

    /// Makes timers of the fake runner.
    fn fake_timer_factory(runner: Arc<FakeRunner>) -> TimerFactory {
        Box::new(move |delay, callback| {
            let state = Arc::new(Mutex::new(TimerState {
                delay,
                desired: None,
                callback: Arc::from(callback),
            }));
            lock(&runner.timers).push(Arc::downgrade(&state));
            Box::new(FakeTimer {
                state,
                clock: Arc::clone(&runner.clock),
            })
        })
    }

    struct Fixture {
        runner: Arc<FakeRunner>,
        fired: Arc<AtomicUsize>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                runner: FakeRunner::new(),
                fired: Arc::new(AtomicUsize::new(0)),
            }
        }

        /// `CreateTimerCallback()`: counts the firings.
        fn callback(&self) -> Box<dyn FnMut() + Send> {
            let fired = Arc::clone(&self.fired);
            Box::new(move || {
                fired.fetch_add(1, Ordering::SeqCst);
            })
        }

        fn fired_count(&self) -> usize {
            self.fired.load(Ordering::SeqCst)
        }

        fn holder(&self) -> Arc<RetainingOneShotTimerHolder> {
            RetainingOneShotTimerHolder::new(
                TimeDelta::from_millis(100),
                TimeDelta::from_millis(50),
                Arc::clone(&self.runner) as Arc<dyn SingleThreadTaskRunner>,
                self.callback(),
                fake_timer_factory(Arc::clone(&self.runner)),
            )
        }

        fn advance(&self, millis: i64) {
            self.runner.fast_forward_by(TimeDelta::from_millis(millis));
        }

        /// `PostToThreadPoolAndWait()`: runs `task` on another thread and waits
        /// for it, then runs the posted tasks on this one.
        fn post_to_other_thread_and_wait(&self, task: impl FnOnce() + Send + 'static) {
            thread::spawn(task).join().ok();
            self.runner.run_posted_tasks();
        }
    }

    #[test]
    fn same_thread_usage() {
        let fixture = Fixture::new();
        let timer = fixture.holder();
        timer.reset_timer_if_necessary();
        fixture.advance(101);
        assert_eq!(fixture.fired_count(), 1);
        timer.reset_timer_if_necessary();
        fixture.advance(20);
        // The timer should not reset given that the remaining time to fire is
        // greater than the min delay to reset.
        timer.reset_timer_if_necessary();
        fixture.advance(81);
        assert_eq!(fixture.fired_count(), 2);
        timer.reset_timer_if_necessary();
        fixture.advance(51);
        // The timer should reset because the remaining time to fire is less
        // than the min delay to reset.
        timer.reset_timer_if_necessary();
        fixture.advance(50);
        // Verify that the timer hasn't been fired again.
        assert_eq!(fixture.fired_count(), 2);
        fixture.advance(51);
        assert_eq!(fixture.fired_count(), 3);
        timer.destroy_timer();
    }

    #[test]
    fn multi_thread_usage() {
        let fixture = Fixture::new();
        let timer = fixture.holder();
        let t = Arc::clone(&timer);
        fixture.post_to_other_thread_and_wait(move || t.reset_timer_if_necessary());
        fixture.advance(101);
        assert_eq!(fixture.fired_count(), 1);
        let t = Arc::clone(&timer);
        fixture.post_to_other_thread_and_wait(move || t.reset_timer_if_necessary());
        fixture.advance(50);
        let t = Arc::clone(&timer);
        fixture.post_to_other_thread_and_wait(move || t.destroy_timer());
        fixture.advance(51);
        // The timer has been destroyed and should not be fired again.
        assert_eq!(fixture.fired_count(), 1);
    }
}
