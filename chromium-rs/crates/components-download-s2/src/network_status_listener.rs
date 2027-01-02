// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/network/network_status_listener.h` and
//! `network_status_listener.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use net_base_s5::network_change_notifier::ConnectionType;

/// `NetworkStatusListener::Observer`. Receives connection type changes.
pub trait Observer {
    /// Called after the listener is initialized and ready to use.
    fn on_network_status_ready(&mut self, connection_type: ConnectionType);

    /// Called when the network type is changed.
    fn on_network_changed(&mut self, connection_type: ConnectionType);
}

/// `download::NetworkStatusListener`. The platform implementations are other
/// crates' code; this trait is the part that the download service uses.
pub trait NetworkStatusListener {
    /// Starts to listen to network changes. The observer is held weakly: it
    /// must outlive the listener's use, and a dropped observer receives nothing.
    fn start(&mut self, observer: Weak<RefCell<dyn Observer>>);

    /// Stops to listen to network changes.
    fn stop(&mut self);

    /// Gets the current connection type.
    fn get_connection_type(&self) -> ConnectionType;
}

/// The state that the C++ base class keeps: the observer and the current
/// connection type. Platform listeners build on it.
pub struct NetworkStatusListenerBase {
    observer: Option<Weak<RefCell<dyn Observer>>>,
    connection_type: ConnectionType,
}

impl Default for NetworkStatusListenerBase {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkStatusListenerBase {
    /// Creates a listener with no observer and an unknown connection type
    /// (`CONNECTION_UNKNOWN` in the C++ base class).
    pub fn new() -> Self {
        Self {
            observer: None,
            connection_type: ConnectionType::Unknown,
        }
    }

    /// The observer that `start` set, if it is still alive.
    pub fn observer(&self) -> Option<Rc<RefCell<dyn Observer>>> {
        self.observer.as_ref().and_then(Weak::upgrade)
    }

    /// Records the current connection type.
    pub fn set_connection_type(&mut self, connection_type: ConnectionType) {
        self.connection_type = connection_type;
    }
}

impl NetworkStatusListener for NetworkStatusListenerBase {
    fn start(&mut self, observer: Weak<RefCell<dyn Observer>>) {
        self.observer = Some(observer);
    }

    fn stop(&mut self) {
        self.observer = None;
    }

    fn get_connection_type(&self) -> ConnectionType {
        self.connection_type
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct RecordingObserver {
        ready: Vec<ConnectionType>,
        changed: Vec<ConnectionType>,
    }

    impl Observer for RecordingObserver {
        fn on_network_status_ready(&mut self, connection_type: ConnectionType) {
            self.ready.push(connection_type);
        }

        fn on_network_changed(&mut self, connection_type: ConnectionType) {
            self.changed.push(connection_type);
        }
    }

    #[test]
    fn starts_unknown_without_observer() {
        let listener = NetworkStatusListenerBase::new();
        assert_eq!(listener.get_connection_type(), ConnectionType::Unknown);
        assert!(listener.observer().is_none());
    }

    #[test]
    fn start_keeps_observer_and_stop_drops_it() {
        let observer: Rc<RefCell<dyn Observer>> =
            Rc::new(RefCell::new(RecordingObserver::default()));
        let mut listener = NetworkStatusListenerBase::new();
        listener.start(Rc::downgrade(&observer));
        assert!(listener.observer().is_some());
        listener.stop();
        assert!(listener.observer().is_none());
    }

    #[test]
    fn dropped_observer_is_not_returned() {
        let mut listener = NetworkStatusListenerBase::new();
        {
            let observer: Rc<RefCell<dyn Observer>> =
                Rc::new(RefCell::new(RecordingObserver::default()));
            listener.start(Rc::downgrade(&observer));
        }
        assert!(listener.observer().is_none());
    }

    #[test]
    fn connection_type_is_recorded() {
        let mut listener = NetworkStatusListenerBase::new();
        listener.set_connection_type(ConnectionType::Wifi);
        assert_eq!(listener.get_connection_type(), ConnectionType::Wifi);
        listener.set_connection_type(ConnectionType::Cellular4G);
        assert_eq!(listener.get_connection_type(), ConnectionType::Cellular4G);
    }

    #[test]
    fn observer_receives_calls_through_the_listener() {
        let recorder = Rc::new(RefCell::new(RecordingObserver::default()));
        let observer: Rc<RefCell<dyn Observer>> = recorder.clone();
        let mut listener = NetworkStatusListenerBase::new();
        listener.start(Rc::downgrade(&observer));
        if let Some(target) = listener.observer() {
            target
                .borrow_mut()
                .on_network_status_ready(ConnectionType::Cellular4G);
            target.borrow_mut().on_network_changed(ConnectionType::Wifi);
        }
        assert_eq!(recorder.borrow().ready, vec![ConnectionType::Cellular4G]);
        assert_eq!(recorder.borrow().changed, vec![ConnectionType::Wifi]);
    }
}
