// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/background/connection_notifier.h` and `.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use net_base_s5::network_change_notifier::{
    ConnectionType, NetworkChangeNotifier, NetworkChangeObserver,
};

/// `ConnectionNotifier::ConnectedCallback`: runs once, when a connection exists.
pub type ConnectedCallback = Box<dyn FnOnce()>;

/// Runs the callback when the network becomes connected.
///
/// The notifier registers itself as a network change observer while it lives.
/// The observer that is registered holds only the callback slot, not the
/// notifier, so there is no cycle.
pub struct ConnectionNotifier {
    /// The callback. It is taken out of the slot when it runs.
    callback: Rc<RefCell<Option<ConnectedCallback>>>,
    /// The observer that the network change notifier holds as a `Weak`.
    observer: Rc<dyn NetworkChangeObserver>,
}

/// The observer that forwards the network changes to the callback slot.
struct Observer {
    callback: Rc<RefCell<Option<ConnectedCallback>>>,
}

impl NetworkChangeObserver for Observer {
    fn on_network_changed(&self, connection_type: ConnectionType) {
        run_if_connected(&self.callback, connection_type);
    }
}

/// Takes the callback out of its slot, ends the borrow, and runs it, if the
/// connection type says that a connection exists.
fn run_if_connected(
    callback: &RefCell<Option<ConnectedCallback>>,
    connection_type: ConnectionType,
) {
    if connection_type == ConnectionType::None {
        return;
    }
    // The callback may run code that uses this notifier, so it runs after the
    // borrow has ended. A second notification finds the slot empty and does
    // nothing.
    let taken = callback.borrow_mut().take();
    if let Some(run) = taken {
        run();
    }
}

impl ConnectionNotifier {
    /// `ConnectionNotifier(callback)`: starts observing network changes.
    pub fn new(callback: ConnectedCallback) -> Self {
        let callback = Rc::new(RefCell::new(Some(callback)));
        let observer: Rc<dyn NetworkChangeObserver> = Rc::new(Observer {
            callback: Rc::clone(&callback),
        });
        NetworkChangeNotifier::add_network_change_observer(&observer);
        Self { callback, observer }
    }

    /// `OnNetworkChanged(type)` of the `NetworkChangeObserver` implementation.
    pub fn on_network_changed(&self, connection_type: ConnectionType) {
        run_if_connected(&self.callback, connection_type);
    }
}

impl Drop for ConnectionNotifier {
    fn drop(&mut self) {
        NetworkChangeNotifier::remove_network_change_observer(&self.observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn runs_the_callback_when_connected() {
        let ran = Rc::new(Cell::new(0));
        let ran_in_callback = Rc::clone(&ran);
        let notifier = ConnectionNotifier::new(Box::new(move || {
            ran_in_callback.set(ran_in_callback.get() + 1);
        }));

        notifier.on_network_changed(ConnectionType::None);
        assert_eq!(0, ran.get());

        notifier.on_network_changed(ConnectionType::Unknown);
        assert_eq!(1, ran.get());

        // The callback runs once only.
        notifier.on_network_changed(ConnectionType::Unknown);
        assert_eq!(1, ran.get());
    }

    #[test]
    fn observer_forwards_changes() {
        let ran = Rc::new(Cell::new(false));
        let ran_in_callback = Rc::clone(&ran);
        let slot: Rc<RefCell<Option<ConnectedCallback>>> =
            Rc::new(RefCell::new(Some(Box::new(move || {
                ran_in_callback.set(true)
            }))));
        let observer = Observer {
            callback: Rc::clone(&slot),
        };
        observer.on_network_changed(ConnectionType::None);
        assert!(!ran.get());
        observer.on_network_changed(ConnectionType::Ethernet);
        assert!(ran.get());
        assert!(slot.borrow().is_none());
    }
}
