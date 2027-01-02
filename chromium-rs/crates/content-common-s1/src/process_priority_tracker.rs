// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/process_priority_tracker.h` and `.cc`.
//!
//! The C++ class is a process-wide singleton used on the main thread. Here it
//! is one instance per thread, kept in a `thread_local`. `get_instance` returns
//! an `Rc` to it.

use chromium_base::observers::ObserverList;
use std::cell::Cell;
use std::rc::Rc;

/// `base::Process::Priority`. The discriminants follow the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProcessPriority {
    /// The process does not contribute to content that is currently important
    /// to the user.
    BestEffort = 0,
    /// The process contributes to content that is visible to the user.
    UserVisible = 1,
    /// The process contributes to content that is of the utmost importance to
    /// the user.
    UserBlocking = 2,
}

/// `ProcessPriorityTracker::ProcessPriorityObserver`.
pub trait ProcessPriorityObserver {
    /// Called with the new priority. Refer to `ProcessPriority` for the
    /// meaning of each value. Any value other than `BestEffort` means the
    /// process is in the foreground.
    fn on_priority_changed(&self, process_priority: ProcessPriority);
}

/// `ProcessPriorityTracker`: the overall on-screen priority of a process.
///
/// Must only be used on the thread that called `get_instance` first. Observers
/// are notified synchronously on that thread.
pub struct ProcessPriorityTracker {
    /// `std::optional<base::Process::Priority>`: `None` until the first change.
    process_priority: Cell<Option<ProcessPriority>>,
    observers: ObserverList<dyn ProcessPriorityObserver>,
}

thread_local! {
    static INSTANCE: Rc<ProcessPriorityTracker> = Rc::new(ProcessPriorityTracker::new());
}

impl ProcessPriorityTracker {
    fn new() -> Self {
        Self {
            process_priority: Cell::new(None),
            observers: ObserverList::default(),
        }
    }

    /// Returns the instance of this thread.
    pub fn get_instance() -> Rc<ProcessPriorityTracker> {
        INSTANCE.with(Rc::clone)
    }

    /// Called when the embedder app changes priority. Notifies the observers
    /// synchronously, unless the priority is the same as before.
    pub fn on_process_priority_changed(&self, process_priority: ProcessPriority) {
        if self.process_priority.get() == Some(process_priority) {
            return;
        }
        self.process_priority.set(Some(process_priority));
        self.observers
            .notify(|observer| observer.on_priority_changed(process_priority));
    }

    /// Adds an observer. If the priority is already known, the observer is
    /// notified of it right away.
    pub fn add_observer(&self, observer: &Rc<dyn ProcessPriorityObserver>) {
        self.observers.add(observer);
        if let Some(process_priority) = self.process_priority.get() {
            observer.on_priority_changed(process_priority);
        }
    }

    /// Removes an observer. A removed observer is not notified again.
    pub fn remove_observer(&self, observer: &Rc<dyn ProcessPriorityObserver>) {
        self.observers.remove(observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records every priority it is told about, like a `StrictMock` with the
    /// expected calls.
    #[derive(Default)]
    struct RecordingObserver {
        calls: RefCell<Vec<ProcessPriority>>,
    }

    impl ProcessPriorityObserver for RecordingObserver {
        fn on_priority_changed(&self, process_priority: ProcessPriority) {
            self.calls.borrow_mut().push(process_priority);
        }
    }

    // The tracker is a singleton, so its state carries over between tests.
    // Each test sets a known priority before adding observers. Each test runs
    // on its own thread, so it has its own instance.
    #[test]
    fn notifies_observers() {
        let tracker = ProcessPriorityTracker::get_instance();
        tracker.on_process_priority_changed(ProcessPriority::UserBlocking);

        let recording = Rc::new(RecordingObserver::default());
        let observer: Rc<dyn ProcessPriorityObserver> = recording.clone();

        // The current priority is replayed when the observer is added.
        tracker.add_observer(&observer);
        assert_eq!(
            *recording.calls.borrow(),
            vec![ProcessPriority::UserBlocking]
        );
        recording.calls.borrow_mut().clear();

        tracker.on_process_priority_changed(ProcessPriority::BestEffort);
        assert_eq!(*recording.calls.borrow(), vec![ProcessPriority::BestEffort]);
        recording.calls.borrow_mut().clear();

        // Repeated calls with the same priority are ignored.
        tracker.on_process_priority_changed(ProcessPriority::BestEffort);
        assert!(recording.calls.borrow().is_empty());

        tracker.remove_observer(&observer);

        // A removed observer isn't notified.
        tracker.on_process_priority_changed(ProcessPriority::UserBlocking);
        assert!(recording.calls.borrow().is_empty());
    }
}
