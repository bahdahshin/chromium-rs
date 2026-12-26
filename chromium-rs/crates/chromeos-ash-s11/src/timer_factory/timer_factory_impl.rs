// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/timer_factory/timer_factory_impl.h` and
//! `.cc`.
//!
//! `base::OneShotTimer` is a [`OneShotTimer`] that runs on a
//! [`TaskQueue`]. Its `Start` replaces a running timer, and `Stop` cancels it,
//! as in C++.
//!
//! The test factory is kept per thread, as the C++ keeps it in a
//! `NoDestructor` global.

use std::cell::RefCell;

use chromeos_ash_s4::timer_factory::TimerFactory;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// `base::OneShotTimer`: runs one task after a delay, on a [`TaskQueue`].
pub struct OneShotTimer {
    queue: TaskQueue,
    pending: Option<TaskId>,
}

impl OneShotTimer {
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            pending: None,
        }
    }

    /// Runs `task` after `delay`. A timer that is running is stopped first, so
    /// the earlier task does not run.
    pub fn start(&mut self, delay: TimeDelta, task: impl FnOnce() + 'static) {
        self.stop();
        self.pending = Some(self.queue.post_delayed(delay, task));
    }

    /// Cancels the task if it has not run. Does nothing otherwise.
    pub fn stop(&mut self) {
        if let Some(id) = self.pending.take() {
            self.queue.cancel(id);
        }
    }

    /// Whether the task is still waiting to run.
    pub fn is_running(&self) -> bool {
        self.pending.is_some_and(|id| self.queue.is_pending(id))
    }
}

impl Drop for OneShotTimer {
    /// Destroying a running timer cancels its task, as `base::OneShotTimer`
    /// does.
    fn drop(&mut self) {
        self.stop();
    }
}

/// `ash::timer_factory::TimerFactoryImpl`: the factory that creates the real
/// timers.
pub struct TimerFactoryImpl {
    queue: TaskQueue,
}

/// `TimerFactoryImpl::Factory`: lets a test replace the factory that
/// [`Factory::create`] returns.
pub trait FactoryForTesting {
    /// `CreateInstance()`.
    fn create_instance(&self) -> Box<dyn TimerFactory<OneShotTimer = OneShotTimer>>;
}

thread_local! {
    static TEST_FACTORY: RefCell<Option<Box<dyn FactoryForTesting>>> =
        const { RefCell::new(None) };
}

/// `TimerFactoryImpl::Factory`.
pub struct Factory;

impl Factory {
    /// `Create()`: returns the test factory's instance if one was set, and
    /// otherwise a [`TimerFactoryImpl`] on `queue`.
    pub fn create(queue: TaskQueue) -> Box<dyn TimerFactory<OneShotTimer = OneShotTimer>> {
        let test_instance = TEST_FACTORY.with(|factory| {
            factory
                .borrow()
                .as_ref()
                .map(|factory| factory.create_instance())
        });
        test_instance.unwrap_or_else(|| Box::new(TimerFactoryImpl::new(queue)))
    }

    /// `SetFactoryForTesting()`. Passing `None` removes the test factory.
    pub fn set_factory_for_testing(test_factory: Option<Box<dyn FactoryForTesting>>) {
        TEST_FACTORY.with(|factory| *factory.borrow_mut() = test_factory);
    }
}

impl TimerFactoryImpl {
    fn new(queue: TaskQueue) -> Self {
        Self { queue }
    }
}

impl TimerFactory for TimerFactoryImpl {
    type OneShotTimer = OneShotTimer;

    /// `CreateOneShotTimer()`.
    fn create_one_shot_timer(&mut self) -> Box<OneShotTimer> {
        Box::new(OneShotTimer::new(self.queue.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn timer_runs_task_once_after_delay() {
        let queue = TaskQueue::default();
        let mut factory = TimerFactoryImpl::new(queue.clone());
        let mut timer = factory.create_one_shot_timer();
        let fired = Rc::new(Cell::new(0));
        let counter = fired.clone();
        timer.start(TimeDelta::from_secs(5), move || {
            counter.set(counter.get() + 1)
        });
        assert!(timer.is_running());
        queue.fast_forward_by(TimeDelta::from_secs(4));
        assert_eq!(fired.get(), 0);
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(fired.get(), 1);
        assert!(!timer.is_running());
    }

    #[test]
    fn stop_cancels_the_task() {
        let queue = TaskQueue::default();
        let mut timer = OneShotTimer::new(queue.clone());
        let fired = Rc::new(Cell::new(false));
        let flag = fired.clone();
        timer.start(TimeDelta::from_secs(1), move || flag.set(true));
        timer.stop();
        queue.fast_forward_by(TimeDelta::from_secs(10));
        assert!(!fired.get());
    }

    #[test]
    fn start_replaces_a_running_timer() {
        let queue = TaskQueue::default();
        let mut timer = OneShotTimer::new(queue.clone());
        let first = Rc::new(Cell::new(false));
        let second = Rc::new(Cell::new(false));
        let first_flag = first.clone();
        let second_flag = second.clone();
        timer.start(TimeDelta::from_secs(1), move || first_flag.set(true));
        timer.start(TimeDelta::from_secs(2), move || second_flag.set(true));
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert!(!first.get());
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert!(second.get());
    }

    struct FakeFactory;

    impl FactoryForTesting for FakeFactory {
        fn create_instance(&self) -> Box<dyn TimerFactory<OneShotTimer = OneShotTimer>> {
            Box::new(TimerFactoryImpl::new(TaskQueue::default()))
        }
    }

    #[test]
    fn create_uses_the_test_factory_when_set() {
        Factory::set_factory_for_testing(Some(Box::new(FakeFactory)));
        let mut created = Factory::create(TaskQueue::default());
        let timer = created.create_one_shot_timer();
        assert!(!timer.is_running());
        Factory::set_factory_for_testing(None);
    }
}
