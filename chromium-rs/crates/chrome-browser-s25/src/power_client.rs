// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/nearby_sharing/power_client.{h,cc}`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `PowerClient::Observer`. Both methods do nothing by default.
pub trait PowerObserver {
    /// `SuspendImminent()`.
    fn suspend_imminent(&self) {}

    /// `SuspendDone()`.
    fn suspend_done(&self) {}
}

/// `PowerClient`. The observers are held weakly: an observer that is dropped is
/// skipped.
#[derive(Default)]
pub struct PowerClient {
    observers: ObserverList<dyn PowerObserver>,
    is_suspended: bool,
}

impl PowerClient {
    /// `PowerClient()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver(Observer*)`.
    pub fn add_observer(&self, observer: &Rc<dyn PowerObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver(Observer*)`.
    pub fn remove_observer(&self, observer: &Rc<dyn PowerObserver>) {
        self.observers.remove(observer);
    }

    /// `IsSuspended()`.
    pub fn is_suspended(&self) -> bool {
        self.is_suspended
    }

    /// `SetSuspended(bool)`. Tells each observer, in order, that the suspend is
    /// imminent or done.
    pub fn set_suspended(&mut self, is_suspended: bool) {
        self.is_suspended = is_suspended;
        self.observers.notify(|observer| {
            if is_suspended {
                observer.suspend_imminent();
            } else {
                observer.suspend_done();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the calls it gets.
    #[derive(Default)]
    struct Recorder {
        calls: RefCell<Vec<&'static str>>,
    }

    impl PowerObserver for Recorder {
        fn suspend_imminent(&self) {
            self.calls.borrow_mut().push("imminent");
        }
        fn suspend_done(&self) {
            self.calls.borrow_mut().push("done");
        }
    }

    #[test]
    fn starts_not_suspended() {
        assert!(!PowerClient::new().is_suspended());
    }

    #[test]
    fn observers_are_told_of_suspend_and_resume() {
        let mut client = PowerClient::new();
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn PowerObserver> = recorder.clone();
        client.add_observer(&observer);
        client.set_suspended(true);
        assert!(client.is_suspended());
        client.set_suspended(false);
        assert!(!client.is_suspended());
        assert_eq!(*recorder.calls.borrow(), ["imminent", "done"]);
    }

    #[test]
    fn removed_observer_is_not_told() {
        let mut client = PowerClient::new();
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn PowerObserver> = recorder.clone();
        client.add_observer(&observer);
        client.remove_observer(&observer);
        client.set_suspended(true);
        assert!(recorder.calls.borrow().is_empty());
    }

    #[test]
    fn default_observer_methods_do_nothing() {
        struct Silent;
        impl PowerObserver for Silent {}
        let mut client = PowerClient::new();
        let observer: Rc<dyn PowerObserver> = Rc::new(Silent);
        client.add_observer(&observer);
        client.set_suspended(true);
        client.set_suspended(false);
        assert!(!client.is_suspended());
    }
}
