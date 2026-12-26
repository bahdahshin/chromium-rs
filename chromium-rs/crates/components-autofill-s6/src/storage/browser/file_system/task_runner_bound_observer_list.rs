// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/task_runner_bound_observer_list.h`.
//!
//! The C++ keeps a `std::map` of observers, ordered by pointer. This port keeps
//! the observers in the order they were added. Observers are shared with `Rc`,
//! and the task runner that they are notified on is a [`SequencedTaskRunner`].

use std::cell::RefCell;
use std::rc::Rc;

use sql_s1::file_observers::FileAccessObserver;

/// The task runner that a list posts its notifications to. Stands in for
/// `base::SequencedTaskRunner`.
pub trait SequencedTaskRunner {
    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `PostTask`.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

type Entry<O> = (Rc<RefCell<O>>, Option<Rc<dyn SequencedTaskRunner>>);

/// `TaskRunnerBoundObserverList<Observer>`: observers, each with the task runner
/// that it is notified on. Adding an observer returns a new list, and leaves this
/// one as it is.
pub struct TaskRunnerBoundObserverList<O: ?Sized> {
    observers: Vec<Entry<O>>,
}

impl<O: ?Sized> Clone for TaskRunnerBoundObserverList<O> {
    fn clone(&self) -> Self {
        Self {
            observers: self.observers.clone(),
        }
    }
}

impl<O: ?Sized> Default for TaskRunnerBoundObserverList<O> {
    /// Creates an empty list.
    fn default() -> Self {
        Self {
            observers: Vec::new(),
        }
    }
}

impl<O: ?Sized> TaskRunnerBoundObserverList<O> {
    /// Creates a new list with the given observers.
    pub fn new(observers: Vec<Entry<O>>) -> Self {
        Self { observers }
    }

    /// Returns a new list with `observer` added. `runner_to_notify` may be `None`,
    /// and then the notifications are dispatched on the current task runner. An
    /// observer that is already in the list is not added again, as with
    /// `std::map::insert`.
    pub fn add_observer(
        &self,
        observer: Rc<RefCell<O>>,
        runner_to_notify: Option<Rc<dyn SequencedTaskRunner>>,
    ) -> Self {
        let mut observers = self.observers.clone();
        if !observers
            .iter()
            .any(|(existing, _)| Rc::ptr_eq(existing, &observer))
        {
            observers.push((observer, runner_to_notify));
        }
        Self { observers }
    }

    /// Disables every observer, so that it is told nothing more.
    pub fn shutdown(&self)
    where
        O: Disable,
    {
        for (observer, _) in &self.observers {
            observer.borrow_mut().disable();
        }
    }

    /// Calls `method` on every observer, on the task runner that was given to
    /// `add_observer`. When there is no runner, or the current sequence is that
    /// runner, `method` runs now.
    pub fn notify<F>(&self, method: F)
    where
        F: Fn(&mut O) + Clone + 'static,
        O: 'static,
    {
        for (observer, runner) in &self.observers {
            match runner {
                Some(runner) if !runner.runs_tasks_in_current_sequence() => {
                    let observer = Rc::clone(observer);
                    let method = method.clone();
                    runner.post_task(Box::new(move || method(&mut observer.borrow_mut())));
                }
                _ => method(&mut observer.borrow_mut()),
            }
        }
    }
}

/// The `disable` method of the observer interfaces.
pub trait Disable {
    /// `Disable()`: stops the observer from being told anything more.
    fn disable(&mut self);
}

impl<U> Disable for dyn FileAccessObserver<U> {
    fn disable(&mut self) {
        FileAccessObserver::disable(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A runner that records the posted tasks, and runs them when `run` is called.
    struct FakeRunner {
        in_sequence: bool,
        tasks: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl SequencedTaskRunner for FakeRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            self.in_sequence
        }

        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().push(task);
        }
    }

    struct Counter {
        count: Rc<Cell<i32>>,
        disabled: bool,
    }

    impl Disable for Counter {
        fn disable(&mut self) {
            self.disabled = true;
        }
    }

    #[test]
    fn notify_runs_now_without_runner_or_in_sequence() {
        let count = Rc::new(Cell::new(0));
        let observer = Rc::new(RefCell::new(Counter {
            count: Rc::clone(&count),
            disabled: false,
        }));
        let runner = Rc::new(FakeRunner {
            in_sequence: true,
            tasks: RefCell::new(Vec::new()),
        });
        let list = TaskRunnerBoundObserverList::<Counter>::default()
            .add_observer(Rc::clone(&observer), Some(runner.clone()))
            .add_observer(
                Rc::new(RefCell::new(Counter {
                    count: Rc::clone(&count),
                    disabled: false,
                })),
                None,
            );
        list.notify(|counter: &mut Counter| counter.count.set(counter.count.get() + 1));
        assert_eq!(count.get(), 2);
        assert!(runner.tasks.borrow().is_empty());
    }

    #[test]
    fn notify_posts_to_other_runner_and_shutdown_disables() {
        let count = Rc::new(Cell::new(0));
        let observer = Rc::new(RefCell::new(Counter {
            count: Rc::clone(&count),
            disabled: false,
        }));
        let runner = Rc::new(FakeRunner {
            in_sequence: false,
            tasks: RefCell::new(Vec::new()),
        });
        let list = TaskRunnerBoundObserverList::<Counter>::default()
            .add_observer(Rc::clone(&observer), Some(runner.clone()));
        list.notify(|counter: &mut Counter| counter.count.set(counter.count.get() + 1));
        assert_eq!(count.get(), 0);
        let tasks: Vec<Box<dyn FnOnce()>> = runner.tasks.borrow_mut().drain(..).collect();
        for task in tasks {
            task();
        }
        assert_eq!(count.get(), 1);
        list.shutdown();
        assert!(observer.borrow().disabled);
    }

    #[test]
    fn add_observer_ignores_duplicates() {
        let count = Rc::new(Cell::new(0));
        let observer = Rc::new(RefCell::new(Counter {
            count,
            disabled: false,
        }));
        let list = TaskRunnerBoundObserverList::<Counter>::default()
            .add_observer(Rc::clone(&observer), None)
            .add_observer(Rc::clone(&observer), None);
        assert_eq!(list.observers.len(), 1);
        assert!(TaskRunnerBoundObserverList::<Counter>::default()
            .observers
            .is_empty());
    }
}
