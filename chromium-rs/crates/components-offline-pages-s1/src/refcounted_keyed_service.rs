// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/keyed_service/core/refcounted_keyed_service.h` and `.cc`.
//!
//! The C++ class is reference counted, and the last reference may delete it on
//! another sequence. In Rust a service is held in an `Rc`. The task runner
//! that it must be deleted on is kept in [`RefcountedKeyedServiceBase`], and
//! [`destruct`] deletes the service, either here or on that runner.

use std::rc::Rc;

/// `base::SequencedTaskRunner`, as the destruction of a service needs it.
pub trait SequencedTaskRunner {
    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `DeleteSoon(FROM_HERE, obj)`: runs `delete` on this sequence, later.
    fn delete_soon(&self, delete: Box<dyn FnOnce()>);
}

/// `RefcountedKeyedService`: a service that is shared, and that shuts down on
/// the UI thread.
pub trait RefcountedKeyedService {
    /// Drops the references that the service holds. This runs on the UI
    /// thread, and is the only point where that is guaranteed.
    fn shutdown_on_ui_thread(&self);
}

/// The state of `RefcountedKeyedService` that the base class keeps.
#[derive(Clone, Default)]
pub struct RefcountedKeyedServiceBase {
    /// The sequence that the service must be deleted on, if any.
    task_runner: Option<Rc<dyn SequencedTaskRunner>>,
}

impl RefcountedKeyedServiceBase {
    /// The default constructor: the service may be deleted on any sequence.
    pub fn new() -> Self {
        Self { task_runner: None }
    }

    /// The constructor that sets the sequence where the service is deleted.
    pub fn with_task_runner(task_runner: Rc<dyn SequencedTaskRunner>) -> Self {
        Self {
            task_runner: Some(task_runner),
        }
    }

    /// The sequence where the service is deleted, if one is set.
    pub fn task_runner(&self) -> Option<&Rc<dyn SequencedTaskRunner>> {
        self.task_runner.as_ref()
    }
}

/// `impl::RefcountedKeyedServiceTraits::Destruct`: deletes `service` on its
/// task runner if that runner does not run tasks in the current sequence, and
/// here otherwise. Pass the runner of the service, as returned by
/// [`RefcountedKeyedServiceBase::task_runner`].
pub fn destruct<T: 'static>(service: Box<T>, task_runner: Option<&Rc<dyn SequencedTaskRunner>>) {
    match task_runner {
        Some(runner) if !runner.runs_tasks_in_current_sequence() => {
            runner.delete_soon(Box::new(move || drop(service)));
        }
        _ => drop(service),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A runner on another sequence, which keeps the deletions it was given.
    struct OtherSequence {
        pending: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl SequencedTaskRunner for OtherSequence {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            false
        }

        fn delete_soon(&self, delete: Box<dyn FnOnce()>) {
            self.pending.borrow_mut().push(delete);
        }
    }

    struct Service {
        base: RefcountedKeyedServiceBase,
        shut_down: Cell<bool>,
    }

    impl RefcountedKeyedService for Service {
        fn shutdown_on_ui_thread(&self) {
            self.shut_down.set(true);
        }
    }

    struct Dropped(Rc<Cell<u32>>);

    impl Drop for Dropped {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[test]
    fn shutdown_is_called() {
        let service = Service {
            base: RefcountedKeyedServiceBase::new(),
            shut_down: Cell::new(false),
        };
        service.shutdown_on_ui_thread();
        assert!(service.shut_down.get());
        assert!(service.base.task_runner().is_none());
    }

    #[test]
    fn destruct_defers_to_the_task_runner_of_another_sequence() {
        let runner = Rc::new(OtherSequence {
            pending: RefCell::new(Vec::new()),
        });
        let as_runner: Rc<dyn SequencedTaskRunner> = runner.clone();
        let base = RefcountedKeyedServiceBase::with_task_runner(Rc::clone(&as_runner));
        let drops = Rc::new(Cell::new(0));
        let service = Box::new(Dropped(Rc::clone(&drops)));
        destruct(service, base.task_runner());
        assert_eq!(drops.get(), 0);
        let pending: Vec<_> = runner.pending.borrow_mut().drain(..).collect();
        assert_eq!(pending.len(), 1);
        for delete in pending {
            delete();
        }
        assert_eq!(drops.get(), 1);
    }

    #[test]
    fn destruct_deletes_here_without_a_task_runner() {
        let drops = Rc::new(Cell::new(0));
        destruct(Box::new(Dropped(Rc::clone(&drops))), None);
        assert_eq!(drops.get(), 1);
    }
}
