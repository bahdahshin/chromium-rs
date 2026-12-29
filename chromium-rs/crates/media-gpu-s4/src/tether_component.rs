// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/tether_component.h` and
//! `tether_component.cc`.
//!
//! The C++ class is a base class with a pure virtual `RequestShutdown`. Here
//! the state (status and observers) is `TetherComponentState`, which an
//! implementor holds, and the trait `TetherComponent` has the methods of the
//! base class with a required `request_shutdown`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `TetherComponent::Observer`.
pub trait TetherComponentObserver {
    /// Called when the component has finished shutting down.
    fn on_shutdown_complete(&self);
}

/// `TetherComponent::Status`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Active,
    ShuttingDown,
    ShutDown,
}

/// `TetherComponent::ShutdownReason`. The values are those of the C++ enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShutdownReason {
    #[default]
    Other = 0,
    UserLoggedOut = 3,
    UserClosedLid = 4,
    PrefDisabled = 5,
    BluetoothDisabled = 6,
    CellularDisabled = 7,
    BluetoothControllerDisappeared = 8,
    MultideviceHostUnverified = 9,
    BetterTogetherSuiteDisabled = 10,
}

/// The state that the `TetherComponent` base class holds: the status and the
/// observers.
#[derive(Default)]
pub struct TetherComponentState {
    status: Status,
    observer_list: ObserverList<dyn TetherComponentObserver>,
}

/// Initializes the Tether component.
pub trait TetherComponent {
    /// The state of the base class.
    fn state(&self) -> &TetherComponentState;

    /// The state of the base class, for changes.
    fn state_mut(&mut self) -> &mut TetherComponentState;

    /// Requests that the Tether component shuts down. If the component can be
    /// shut down synchronously, this causes the component to transition to the
    /// `ShutDown` status immediately. However, if the component requires an
    /// asynchronous shutdown, it transitions to the `ShuttingDown` status; once
    /// an asynchronous shutdown completes, it transitions to the `ShutDown`
    /// status and notifies observers.
    fn request_shutdown(&mut self, shutdown_reason: ShutdownReason);

    /// Adds an observer. Adding the same observer again has no effect.
    fn add_observer(&self, observer: &Rc<dyn TetherComponentObserver>) {
        self.state().observer_list.add(observer);
    }

    /// Removes an observer.
    fn remove_observer(&self, observer: &Rc<dyn TetherComponentObserver>) {
        self.state().observer_list.remove(observer);
    }

    /// The current status.
    fn status(&self) -> Status {
        self.state().status
    }

    /// Changes the status. When the new status is `ShutDown`, every observer
    /// is notified with `on_shutdown_complete`. Nothing happens when the status
    /// does not change.
    fn transition_to_status(&mut self, new_status: Status) {
        let state = self.state_mut();
        if state.status == new_status {
            return;
        }
        state.status = new_status;
        if new_status != Status::ShutDown {
            return;
        }
        state
            .observer_list
            .notify(|observer| observer.on_shutdown_complete());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[derive(Default)]
    struct FakeTetherComponent {
        state: TetherComponentState,
        shutdown_reasons: Vec<ShutdownReason>,
    }

    impl TetherComponent for FakeTetherComponent {
        fn state(&self) -> &TetherComponentState {
            &self.state
        }

        fn state_mut(&mut self) -> &mut TetherComponentState {
            &mut self.state
        }

        fn request_shutdown(&mut self, shutdown_reason: ShutdownReason) {
            self.shutdown_reasons.push(shutdown_reason);
        }
    }

    #[derive(Default)]
    struct CountingObserver {
        shutdown_count: Cell<i32>,
    }

    impl TetherComponentObserver for CountingObserver {
        fn on_shutdown_complete(&self) {
            self.shutdown_count.set(self.shutdown_count.get() + 1);
        }
    }

    #[test]
    fn starts_active() {
        let component = FakeTetherComponent::default();
        assert_eq!(component.status(), Status::Active);
    }

    #[test]
    fn shut_down_notifies_observers_once() {
        let mut component = FakeTetherComponent::default();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn TetherComponentObserver> = observer.clone();
        component.add_observer(&observer_dyn);

        component.transition_to_status(Status::ShuttingDown);
        assert_eq!(observer.shutdown_count.get(), 0);
        component.transition_to_status(Status::ShutDown);
        assert_eq!(observer.shutdown_count.get(), 1);
        // The same status again changes nothing.
        component.transition_to_status(Status::ShutDown);
        assert_eq!(observer.shutdown_count.get(), 1);
        assert_eq!(component.status(), Status::ShutDown);
    }

    #[test]
    fn removed_observer_is_not_notified() {
        let mut component = FakeTetherComponent::default();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn TetherComponentObserver> = observer.clone();
        component.add_observer(&observer_dyn);
        component.remove_observer(&observer_dyn);

        component.transition_to_status(Status::ShutDown);
        assert_eq!(observer.shutdown_count.get(), 0);
    }

    #[test]
    fn request_shutdown_records_the_reason() {
        let mut component = FakeTetherComponent::default();
        component.request_shutdown(ShutdownReason::UserClosedLid);
        assert_eq!(
            component.shutdown_reasons,
            vec![ShutdownReason::UserClosedLid]
        );
    }
}
