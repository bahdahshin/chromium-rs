// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/credentials_cleaner_runner.h/.cc`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use components_feature_engagement_s1::keyed_service::KeyedService;

use crate::credentials_cleaner::{CredentialsCleaner, CredentialsCleanerObserver};

#[derive(Default)]
struct RunnerState {
    cleaning_in_progress: bool,
    cleaning_tasks_queue: VecDeque<Rc<dyn CredentialsCleaner>>,
    /// Incremented by `shutdown`, which invalidates the weak pointers handed
    /// out before it.
    generation: u64,
    /// The observer that the running clean-up reports to. The cleaner holds it
    /// weakly, so it is dropped when the next clean-up starts or on shutdown.
    observer: Option<Rc<RunnerObserver>>,
}

/// The observer that a clean-up reports to. It reaches the runner only through
/// a [`CredentialsCleanerRunnerWeak`], so a completion after `shutdown` does
/// nothing.
struct RunnerObserver {
    runner: CredentialsCleanerRunnerWeak,
}

impl CredentialsCleanerObserver for RunnerObserver {
    fn cleaning_completed(&self) {
        if let Some(runner) = self.runner.upgrade() {
            runner.finish_cleaning();
        }
    }
}

/// A weak pointer to a [`CredentialsCleanerRunner`], as `base::WeakPtr`. It
/// stops working when the runner is shut down.
#[derive(Clone)]
pub struct CredentialsCleanerRunnerWeak {
    runner: Weak<CredentialsCleanerRunner>,
    generation: u64,
}

impl CredentialsCleanerRunnerWeak {
    /// Returns the runner, or `None` if it was destroyed or shut down after
    /// this pointer was taken.
    pub fn upgrade(&self) -> Option<Rc<CredentialsCleanerRunner>> {
        let runner = self.runner.upgrade()?;
        let current = runner.state.borrow().generation;
        (current == self.generation).then_some(runner)
    }
}

/// Runs the clean-up tasks one after another. Each task is started after the
/// previous one reports completion.
///
/// The runner is shared, so it is created in an `Rc`: the cleaners hold a weak
/// reference to it as their observer.
pub struct CredentialsCleanerRunner {
    state: RefCell<RunnerState>,
    weak_self: Weak<Self>,
}

impl CredentialsCleanerRunner {
    /// Creates a runner that is shared through an `Rc`.
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            state: RefCell::new(RunnerState::default()),
            weak_self: weak_self.clone(),
        })
    }

    /// Adds `cleaning_task` to the queue if it still needs to be done.
    pub fn maybe_add_cleaning_task(&self, cleaning_task: Box<dyn CredentialsCleaner>) {
        if cleaning_task.needs_cleaning() {
            self.state
                .borrow_mut()
                .cleaning_tasks_queue
                .push_back(Rc::from(cleaning_task));
        }
    }

    /// Returns whether any cleaning task is queued.
    pub fn has_pending_tasks(&self) -> bool {
        !self.state.borrow().cleaning_tasks_queue.is_empty()
    }

    /// Starts the first queued task, unless a clean-up is already running.
    pub fn start_cleaning(&self) {
        if self.state.borrow().cleaning_in_progress {
            return;
        }
        self.start_cleaning_task();
    }

    /// Returns a weak pointer to this runner. It stops working on `shutdown`.
    pub fn get_weak_ptr(&self) -> CredentialsCleanerRunnerWeak {
        CredentialsCleanerRunnerWeak {
            runner: self.weak_self.clone(),
            generation: self.state.borrow().generation,
        }
    }

    /// Drops all pending cleaning tasks, and invalidates the weak pointers and
    /// the observer of the running clean-up. The cleaners hold references to
    /// password stores, so they must not outlive the first phase of profile
    /// shutdown.
    pub fn shutdown(&self) {
        let (dropped_queue, dropped_observer) = {
            let mut state = self.state.borrow_mut();
            state.generation += 1;
            state.cleaning_in_progress = false;
            (
                std::mem::take(&mut state.cleaning_tasks_queue),
                state.observer.take(),
            )
        };
        // Dropping the cleaners and the observer can run code, so it happens
        // after the borrow is released.
        drop(dropped_queue);
        drop(dropped_observer);
    }

    /// Called by the observer when the running clean-up is completed. The
    /// finished cleaner is removed from the queue, and the next one starts.
    fn finish_cleaning(&self) {
        // After shutdown the queue is empty and a late completion has nothing
        // to do.
        let finished = self.state.borrow_mut().cleaning_tasks_queue.pop_front();
        // The finished cleaner is destroyed before the next one starts.
        let finished_was_present = finished.is_some();
        drop(finished);
        if !finished_was_present {
            return;
        }
        self.start_cleaning_task();
    }

    fn start_cleaning_task(&self) {
        let (task, observer, previous_observer) = {
            let mut state = self.state.borrow_mut();
            state.cleaning_in_progress = !state.cleaning_tasks_queue.is_empty();
            if !state.cleaning_in_progress {
                return;
            }
            // The state is already borrowed, so the weak pointer is built here.
            let observer = Rc::new(RunnerObserver {
                runner: CredentialsCleanerRunnerWeak {
                    runner: self.weak_self.clone(),
                    generation: state.generation,
                },
            });
            let previous_observer = state.observer.replace(observer.clone());
            (
                state.cleaning_tasks_queue.front().cloned(),
                observer,
                previous_observer,
            )
        };
        // The previous observer is dropped after the borrow is released.
        drop(previous_observer);
        if let Some(task) = task {
            let observer: Rc<dyn CredentialsCleanerObserver> = observer;
            task.start_cleaning(Rc::downgrade(&observer));
        }
    }
}

impl KeyedService for CredentialsCleanerRunner {
    fn shutdown(&mut self) {
        CredentialsCleanerRunner::shutdown(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A cleaner that records how it was used.
    struct MockCleaner {
        needs_cleaning: bool,
        start_count: Cell<usize>,
        observer: RefCell<Option<Weak<dyn CredentialsCleanerObserver>>>,
    }

    impl MockCleaner {
        fn new(needs_cleaning: bool) -> Rc<Self> {
            Rc::new(Self {
                needs_cleaning,
                start_count: Cell::new(0),
                observer: RefCell::new(None),
            })
        }

        /// Reports completion to the observer, as the real cleaner does when
        /// its asynchronous work is done.
        fn complete(&self) {
            let observer = self.observer.borrow().clone();
            if let Some(observer) = observer.and_then(|w| w.upgrade()) {
                observer.cleaning_completed();
            }
        }
    }

    impl CredentialsCleaner for Rc<MockCleaner> {
        fn needs_cleaning(&self) -> bool {
            self.needs_cleaning
        }

        fn start_cleaning(&self, observer: Weak<dyn CredentialsCleanerObserver>) {
            self.start_count.set(self.start_count.get() + 1);
            *self.observer.borrow_mut() = Some(observer);
        }
    }

    fn boxed(cleaner: &Rc<MockCleaner>) -> Box<dyn CredentialsCleaner> {
        Box::new(cleaner.clone())
    }

    #[test]
    fn non_empty_tasks() {
        const CLEANERS_COUNT: usize = 5;
        let runner = CredentialsCleanerRunner::new();
        let cleaners: Vec<Rc<MockCleaner>> = (0..CLEANERS_COUNT)
            .map(|_| MockCleaner::new(true))
            .collect();
        for cleaner in &cleaners {
            runner.maybe_add_cleaning_task(boxed(cleaner));
        }
        runner.start_cleaning();
        for (i, cleaner) in cleaners.iter().enumerate() {
            assert_eq!(cleaner.start_count.get(), 1, "cleaner {i} started once");
            cleaner.complete();
        }
        for cleaner in &cleaners {
            assert_eq!(cleaner.start_count.get(), 1);
        }
        assert!(!runner.has_pending_tasks());
    }

    #[test]
    fn can_be_called_again_after_finished() {
        let runner = CredentialsCleanerRunner::new();
        let cleaner1 = MockCleaner::new(true);
        let cleaner2 = MockCleaner::new(true);
        runner.maybe_add_cleaning_task(boxed(&cleaner1));
        runner.start_cleaning();
        cleaner1.complete();
        runner.maybe_add_cleaning_task(boxed(&cleaner2));
        runner.start_cleaning();
        assert_eq!(cleaner2.start_count.get(), 1);
        cleaner2.complete();
        assert!(!runner.has_pending_tasks());
    }

    #[test]
    fn can_be_called_again_before_finished() {
        let runner = CredentialsCleanerRunner::new();
        let cleaner1 = MockCleaner::new(true);
        let cleaner2 = MockCleaner::new(true);
        runner.maybe_add_cleaning_task(boxed(&cleaner1));
        runner.start_cleaning();
        runner.maybe_add_cleaning_task(boxed(&cleaner2));
        runner.start_cleaning();
        // The second start is ignored while the first clean-up runs.
        assert_eq!(cleaner2.start_count.get(), 0);
        cleaner1.complete();
        assert_eq!(cleaner2.start_count.get(), 1);
        cleaner2.complete();
        assert!(!runner.has_pending_tasks());
    }

    #[test]
    fn shutdown_drops_pending_tasks() {
        let runner = CredentialsCleanerRunner::new();
        let weak_runner = runner.get_weak_ptr();
        let cleaner = MockCleaner::new(true);
        let weak_cleaner = Rc::downgrade(&cleaner);
        runner.maybe_add_cleaning_task(boxed(&cleaner));
        assert!(runner.has_pending_tasks());
        drop(cleaner);
        assert!(weak_cleaner.upgrade().is_some());
        runner.shutdown();
        assert!(weak_cleaner.upgrade().is_none());
        assert!(!runner.has_pending_tasks());
        assert!(weak_runner.upgrade().is_none());
        // Calling start_cleaning() after shutdown has nothing to run.
        runner.start_cleaning();
        assert!(!runner.has_pending_tasks());
    }

    #[test]
    fn completion_after_shutdown_does_nothing() {
        let runner = CredentialsCleanerRunner::new();
        let cleaner1 = MockCleaner::new(true);
        runner.maybe_add_cleaning_task(boxed(&cleaner1));
        runner.start_cleaning();
        assert_eq!(cleaner1.start_count.get(), 1);
        runner.shutdown();
        // The observer of the shut-down clean-up is gone, so its late
        // completion does not start the next clean-up.
        let cleaner2 = MockCleaner::new(true);
        runner.maybe_add_cleaning_task(boxed(&cleaner2));
        cleaner1.complete();
        assert_eq!(cleaner2.start_count.get(), 0);
        assert!(runner.has_pending_tasks());
        runner.start_cleaning();
        assert_eq!(cleaner2.start_count.get(), 1);
    }

    #[test]
    fn cleaner_that_does_not_need_cleaning_is_not_queued() {
        let runner = CredentialsCleanerRunner::new();
        let cleaner = MockCleaner::new(false);
        runner.maybe_add_cleaning_task(boxed(&cleaner));
        assert!(!runner.has_pending_tasks());
        runner.start_cleaning();
        assert_eq!(cleaner.start_count.get(), 0);
    }
}
