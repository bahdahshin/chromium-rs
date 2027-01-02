// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/content/initialization_task.h` and `.cc`.
//!
//! The C++ class is a base class with a pure virtual `IsInitialized`. Here the
//! observers and the notification are [`InitializationTask`], and the owner
//! implements [`IsInitialized`] for its own state. Observers are held weakly,
//! as the C++ `ObserverList` does not own them.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `InitializationTask::Observer`.
pub trait InitializationTaskObserver {
    /// `OnInitialized`: called when the observed task has initialized.
    fn on_initialized(&self, initialization_task: &InitializationTask);
}

/// The pure virtual `InitializationTask::IsInitialized`: whether the task has
/// initialized.
pub trait IsInitialized {
    fn is_initialized(&self) -> bool;
}

/// `InitializationTask`: notifies its observers once it has initialized.
#[derive(Default)]
pub struct InitializationTask {
    /// The list of observers for this initialization task.
    observers: ObserverList<dyn InitializationTaskObserver>,
    /// Whether `notify_initialized` has been called.
    has_notified: Cell<bool>,
}

impl InitializationTask {
    /// `AddInitializationObserver`: adds the observer. Adding one twice has no
    /// effect.
    pub fn add_initialization_observer(&self, observer: &Rc<dyn InitializationTaskObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveInitializationObserver`.
    pub fn remove_initialization_observer(&self, observer: &Rc<dyn InitializationTaskObserver>) {
        self.observers.remove(observer);
    }

    /// `NotifyInitialized`: notifies all observers. It should be called at most
    /// once, as the C++ `DCHECK` says.
    pub fn notify_initialized(&self) {
        debug_assert!(!self.has_notified.get());
        self.has_notified.set(true);
        self.observers
            .notify(|observer| observer.on_initialized(self));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// An observer that records the task it was told about, and removes itself
    /// from the task when it is notified, as in the sample of the header.
    struct Recorder {
        calls: RefCell<usize>,
        removed_during_call: bool,
        task: Rc<InitializationTask>,
        this: RefCell<Option<std::rc::Weak<Recorder>>>,
    }

    impl InitializationTaskObserver for Recorder {
        fn on_initialized(&self, initialization_task: &InitializationTask) {
            *self.calls.borrow_mut() += 1;
            if self.removed_during_call {
                if let Some(me) = self.this.borrow().as_ref().and_then(std::rc::Weak::upgrade) {
                    let as_observer: Rc<dyn InitializationTaskObserver> = me;
                    initialization_task.remove_initialization_observer(&as_observer);
                }
            }
        }
    }

    fn recorder(task: &Rc<InitializationTask>, removed_during_call: bool) -> Rc<Recorder> {
        let recorder = Rc::new(Recorder {
            calls: RefCell::new(0),
            removed_during_call,
            task: Rc::clone(task),
            this: RefCell::new(None),
        });
        *recorder.this.borrow_mut() = Some(Rc::downgrade(&recorder));
        recorder
    }

    #[test]
    fn observers_are_notified_once() {
        let task = Rc::new(InitializationTask::default());
        let observer = recorder(&task, false);
        let as_observer: Rc<dyn InitializationTaskObserver> = observer.clone();
        task.add_initialization_observer(&as_observer);
        task.notify_initialized();
        assert_eq!(*observer.calls.borrow(), 1);
        assert!(Rc::ptr_eq(&observer.task, &task));
    }

    #[test]
    fn removed_observer_is_not_notified() {
        let task = Rc::new(InitializationTask::default());
        let observer = recorder(&task, false);
        let as_observer: Rc<dyn InitializationTaskObserver> = observer.clone();
        task.add_initialization_observer(&as_observer);
        task.remove_initialization_observer(&as_observer);
        task.notify_initialized();
        assert_eq!(*observer.calls.borrow(), 0);
    }

    #[test]
    fn observer_can_remove_itself_while_notified() {
        let task = Rc::new(InitializationTask::default());
        let first = recorder(&task, true);
        let second = recorder(&task, false);
        let first_observer: Rc<dyn InitializationTaskObserver> = first.clone();
        let second_observer: Rc<dyn InitializationTaskObserver> = second.clone();
        task.add_initialization_observer(&first_observer);
        task.add_initialization_observer(&second_observer);
        task.notify_initialized();
        assert_eq!(*first.calls.borrow(), 1);
        assert_eq!(*second.calls.borrow(), 1);
    }
}
