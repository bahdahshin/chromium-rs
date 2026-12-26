// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/sequence_deleter.{h,cc}`.
//!
//! `base::OnTaskRunnerDeleter` posts the deletion to its task runner. This one
//! deletes at once when the caller is already on that sequence. The task runner
//! is the [`SequencedTaskRunner`] trait, because `chromium_base::task::TaskQueue`
//! does not say which sequence is current.
//!
//! The C++ `operator()(const T*)` takes a raw pointer that the caller gave up.
//! Here it takes an `Option<Box<T>>`, and a `None` does nothing.

/// The part of `base::SequencedTaskRunner` that the deleter uses.
pub trait SequencedTaskRunner {
    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `DeleteSoon(FROM_HERE, ptr)`: runs `deleter` later, on the task runner.
    fn delete_soon(&self, deleter: Box<dyn FnOnce()>);
}

/// `webnn::OnTaskRunnerDeleter`: deletes an object on a task runner's sequence.
pub struct OnTaskRunnerDeleter<R: SequencedTaskRunner> {
    /// The task runner that the object is deleted on.
    pub task_runner: R,
}

impl<R: SequencedTaskRunner> OnTaskRunnerDeleter<R> {
    /// `OnTaskRunnerDeleter(task_runner)`.
    pub fn new(task_runner: R) -> Self {
        Self { task_runner }
    }

    /// `operator()(const T* ptr)`. Deletes `ptr` now if the caller is on the
    /// task runner's sequence, and posts the deletion otherwise. A `None` is
    /// ignored.
    pub fn call<T: 'static>(&self, ptr: Option<Box<T>>) {
        let Some(ptr) = ptr else {
            return;
        };
        if self.task_runner.runs_tasks_in_current_sequence() {
            drop(ptr);
        } else {
            self.task_runner.delete_soon(Box::new(move || drop(ptr)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    struct FakeRunner {
        on_sequence: bool,
        posted: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl SequencedTaskRunner for Rc<FakeRunner> {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            self.on_sequence
        }

        fn delete_soon(&self, deleter: Box<dyn FnOnce()>) {
            self.posted.borrow_mut().push(deleter);
        }
    }

    struct Probe(Rc<Cell<u32>>);

    impl Drop for Probe {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[test]
    fn deletes_now_on_the_sequence() {
        let runner = Rc::new(FakeRunner {
            on_sequence: true,
            posted: RefCell::new(Vec::new()),
        });
        let drops = Rc::new(Cell::new(0));
        let deleter = OnTaskRunnerDeleter::new(runner.clone());
        deleter.call(Some(Box::new(Probe(drops.clone()))));
        assert_eq!(drops.get(), 1);
        assert!(runner.posted.borrow().is_empty());
    }

    #[test]
    fn posts_the_deletion_off_the_sequence() {
        let runner = Rc::new(FakeRunner {
            on_sequence: false,
            posted: RefCell::new(Vec::new()),
        });
        let drops = Rc::new(Cell::new(0));
        let deleter = OnTaskRunnerDeleter::new(runner.clone());
        deleter.call(Some(Box::new(Probe(drops.clone()))));
        assert_eq!(drops.get(), 0);
        let posted = std::mem::take(&mut *runner.posted.borrow_mut());
        assert_eq!(posted.len(), 1);
        for task in posted {
            task();
        }
        assert_eq!(drops.get(), 1);
    }

    #[test]
    fn null_pointer_is_ignored() {
        let runner = Rc::new(FakeRunner {
            on_sequence: false,
            posted: RefCell::new(Vec::new()),
        });
        let deleter = OnTaskRunnerDeleter::new(runner.clone());
        deleter.call::<u32>(None);
        assert!(runner.posted.borrow().is_empty());
    }
}
