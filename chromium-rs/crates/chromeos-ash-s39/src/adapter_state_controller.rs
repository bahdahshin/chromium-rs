// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/bluetooth_config/adapter_state_controller.h`
//! and `.cc`: the interface of the controller of the Bluetooth adapter state.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_mojom::chromeos::ash::services::bluetooth_config::public::mojom::cros_bluetooth_config::BluetoothSystemState;

/// `AdapterStateController::Observer`.
pub trait AdapterStateObserver {
    /// Called when the state has changed. Use
    /// [`AdapterStateController::get_adapter_state`] to retrieve the updated
    /// state.
    fn on_adapter_state_changed(&self);
}

/// `bluetooth_config::AdapterStateController`. Implementations keep their
/// observers in the list that [`Self::observers`] returns.
pub trait AdapterStateController {
    /// The observers. Implementations store an [`ObserverList`] and return it.
    fn observers(&self) -> &ObserverList<dyn AdapterStateObserver>;

    /// Returns the system state as obtained from the Bluetooth adapter.
    fn get_adapter_state(&self) -> BluetoothSystemState;

    /// Turns Bluetooth on or off. If Bluetooth is unavailable or already in the
    /// desired state, this is a no-op. This does not save `enabled` to prefs.
    /// If it should be saved to prefs, the power controller's
    /// `set_bluetooth_enabled_state` should be used instead.
    fn set_bluetooth_enabled_state(&self, enabled: bool);

    fn add_observer(&self, observer: &Rc<dyn AdapterStateObserver>) {
        self.observers().add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn AdapterStateObserver>) {
        self.observers().remove(observer);
    }

    /// Notifies all observers of property changes. Implementations call this
    /// when the state changes.
    fn notify_adapter_state_changed(&self) {
        self.observers()
            .notify(|observer| observer.on_adapter_state_changed());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    /// A controller with a fixed state, which records the calls.
    struct FakeController {
        observers: ObserverList<dyn AdapterStateObserver>,
        state: Cell<BluetoothSystemState>,
        enabled_requests: RefCell<Vec<bool>>,
    }

    impl FakeController {
        fn new(state: BluetoothSystemState) -> Self {
            Self {
                observers: ObserverList::default(),
                state: Cell::new(state),
                enabled_requests: RefCell::new(Vec::new()),
            }
        }
    }

    impl AdapterStateController for FakeController {
        fn observers(&self) -> &ObserverList<dyn AdapterStateObserver> {
            &self.observers
        }

        fn get_adapter_state(&self) -> BluetoothSystemState {
            self.state.get()
        }

        fn set_bluetooth_enabled_state(&self, enabled: bool) {
            self.enabled_requests.borrow_mut().push(enabled);
        }
    }

    #[derive(Default)]
    struct CountingObserver {
        calls: Cell<u32>,
    }

    impl AdapterStateObserver for CountingObserver {
        fn on_adapter_state_changed(&self) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    #[test]
    fn notify_calls_each_added_observer_once() {
        let controller = FakeController::new(BluetoothSystemState::kEnabled);
        let first = Rc::new(CountingObserver::default());
        let second = Rc::new(CountingObserver::default());
        let first_dyn: Rc<dyn AdapterStateObserver> = first.clone();
        let second_dyn: Rc<dyn AdapterStateObserver> = second.clone();
        controller.add_observer(&first_dyn);
        controller.add_observer(&second_dyn);
        // Adding the same observer again has no effect.
        controller.add_observer(&first_dyn);

        controller.notify_adapter_state_changed();

        assert_eq!(first.calls.get(), 1);
        assert_eq!(second.calls.get(), 1);
    }

    #[test]
    fn removed_observer_is_not_notified() {
        let controller = FakeController::new(BluetoothSystemState::kDisabled);
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn AdapterStateObserver> = observer.clone();
        controller.add_observer(&observer_dyn);
        controller.remove_observer(&observer_dyn);

        controller.notify_adapter_state_changed();

        assert_eq!(observer.calls.get(), 0);
    }

    #[test]
    fn state_and_enable_requests_pass_through() {
        let controller = FakeController::new(BluetoothSystemState::kUnavailable);
        assert_eq!(
            controller.get_adapter_state(),
            BluetoothSystemState::kUnavailable
        );
        controller.set_bluetooth_enabled_state(true);
        controller.set_bluetooth_enabled_state(false);
        assert_eq!(*controller.enabled_requests.borrow(), vec![true, false]);
    }
}
