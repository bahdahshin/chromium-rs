// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/network/network_status_listener_impl.h` and
//! `network_status_listener_impl.cc`.
//!
//! The C++ class listens to `network::NetworkConnectionTracker`, which is a
//! service of another process. That class is taken as the trait
//! [`NetworkConnectionTracker`]. The base class `NetworkStatusListener` is the
//! one of `components-download-s2`.
//!
//! The C++ `raw_ptr` to the tracker is an `Rc<RefCell<dyn _>>` here, since the
//! tracker is shared with its other users. The listener is observed through a
//! small target that holds a `Weak` to the shared state, so the tracker does
//! not keep the listener alive.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_download_s2::network_status_listener::{
    NetworkStatusListener, NetworkStatusListenerBase, Observer,
};
use net_base_s5::network_change_notifier::ConnectionType;

/// `network::NetworkConnectionTracker::NetworkConnectionObserver`.
pub trait NetworkConnectionObserver {
    /// Called when the connection type changes.
    fn on_connection_changed(&mut self, connection_type: ConnectionType);
}

/// `network::NetworkConnectionTracker`: the connection type, and the observers
/// of its changes.
pub trait NetworkConnectionTracker {
    /// Adds an observer. It is held weakly.
    fn add_network_connection_observer(
        &mut self,
        observer: Weak<RefCell<dyn NetworkConnectionObserver>>,
    );

    /// Removes an observer that was added with the same pointer.
    fn remove_network_connection_observer(
        &mut self,
        observer: &Weak<RefCell<dyn NetworkConnectionObserver>>,
    );

    /// `GetConnectionType(type, callback)`. Returns `Some(type)` when the answer
    /// is known now (the C++ returns true and writes `*type`). Returns `None`
    /// when the answer comes later, and `callback` then runs once with it. The
    /// callback never runs inside this call.
    fn get_connection_type(
        &mut self,
        callback: Box<dyn FnOnce(ConnectionType)>,
    ) -> Option<ConnectionType>;
}

/// The state that the listener and its observer target share.
struct Core {
    base: NetworkStatusListenerBase,
}

/// Forwards the tracker's changes to the listener. Held by the listener, and
/// seen by the tracker only through a `Weak`.
struct ConnectionTarget {
    core: Weak<RefCell<Core>>,
}

impl NetworkConnectionObserver for ConnectionTarget {
    fn on_connection_changed(&mut self, connection_type: ConnectionType) {
        if let Some(core) = self.core.upgrade() {
            deliver_changed(&core, connection_type);
        }
    }
}

/// `NetworkStatusListenerImpl::OnConnectionChanged`. The observer is called
/// with no borrow held.
fn deliver_changed(core: &Rc<RefCell<Core>>, connection_type: ConnectionType) {
    let observer = {
        let mut core = core.borrow_mut();
        core.base.set_connection_type(connection_type);
        core.base.observer()
    };
    if let Some(observer) = observer {
        observer.borrow_mut().on_network_changed(connection_type);
    }
}

/// `NetworkStatusListenerImpl::OnNetworkStatusReady`. The observer is called
/// with no borrow held.
fn deliver_ready(core: &Rc<RefCell<Core>>, connection_type: ConnectionType) {
    let observer = {
        let mut core = core.borrow_mut();
        core.base.set_connection_type(connection_type);
        core.base.observer()
    };
    if let Some(observer) = observer {
        observer
            .borrow_mut()
            .on_network_status_ready(connection_type);
    }
}

/// `download::NetworkStatusListenerImpl`.
pub struct NetworkStatusListenerImpl {
    tracker: Rc<RefCell<dyn NetworkConnectionTracker>>,
    core: Rc<RefCell<Core>>,
    target: Rc<RefCell<ConnectionTarget>>,
}

impl NetworkStatusListenerImpl {
    /// Creates a listener for `network_connection_tracker`. It does not
    /// observe the tracker until `start` is called.
    pub fn new(network_connection_tracker: Rc<RefCell<dyn NetworkConnectionTracker>>) -> Self {
        let core = Rc::new(RefCell::new(Core {
            base: NetworkStatusListenerBase::new(),
        }));
        let target = Rc::new(RefCell::new(ConnectionTarget {
            core: Rc::downgrade(&core),
        }));
        Self {
            tracker: network_connection_tracker,
            core,
            target,
        }
    }

    fn target_as_observer(&self) -> Weak<RefCell<dyn NetworkConnectionObserver>> {
        let target: Rc<RefCell<dyn NetworkConnectionObserver>> = self.target.clone();
        Rc::downgrade(&target)
    }
}

impl NetworkStatusListener for NetworkStatusListenerImpl {
    /// Starts to listen. If the tracker answers at once, the observer gets
    /// `on_network_status_ready` before this returns. Otherwise it gets the
    /// answer later.
    fn start(&mut self, observer: Weak<RefCell<dyn Observer>>) {
        self.core.borrow_mut().base.start(observer);
        let observer = self.target_as_observer();
        self.tracker
            .borrow_mut()
            .add_network_connection_observer(observer);

        let core = Rc::downgrade(&self.core);
        let sync_type =
            self.tracker
                .borrow_mut()
                .get_connection_type(Box::new(move |connection_type| {
                    if let Some(core) = core.upgrade() {
                        deliver_ready(&core, connection_type);
                    }
                }));
        if let Some(connection_type) = sync_type {
            deliver_ready(&self.core, connection_type);
        }
    }

    fn stop(&mut self) {
        let observer = self.target_as_observer();
        self.tracker
            .borrow_mut()
            .remove_network_connection_observer(&observer);
        self.core.borrow_mut().base.stop();
    }

    fn get_connection_type(&self) -> ConnectionType {
        self.core.borrow().base.get_connection_type()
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

    /// A tracker that answers with `sync_answer`, or keeps the callback for
    /// later when that is `None`.
    #[derive(Default)]
    struct FakeTracker {
        sync_answer: Option<ConnectionType>,
        observers: Vec<Weak<RefCell<dyn NetworkConnectionObserver>>>,
        pending: Option<Box<dyn FnOnce(ConnectionType)>>,
        get_calls: usize,
    }

    impl NetworkConnectionTracker for FakeTracker {
        fn add_network_connection_observer(
            &mut self,
            observer: Weak<RefCell<dyn NetworkConnectionObserver>>,
        ) {
            self.observers.push(observer);
        }

        fn remove_network_connection_observer(
            &mut self,
            observer: &Weak<RefCell<dyn NetworkConnectionObserver>>,
        ) {
            self.observers.retain(|o| !Weak::ptr_eq(o, observer));
        }

        fn get_connection_type(
            &mut self,
            callback: Box<dyn FnOnce(ConnectionType)>,
        ) -> Option<ConnectionType> {
            self.get_calls += 1;
            match self.sync_answer {
                Some(answer) => Some(answer),
                None => {
                    self.pending = Some(callback);
                    None
                }
            }
        }
    }

    /// Notifies every observer that is still alive, as the tracker does.
    fn notify(tracker: &Rc<RefCell<FakeTracker>>, connection_type: ConnectionType) {
        let observers: Vec<_> = tracker.borrow().observers.clone();
        for observer in observers {
            if let Some(observer) = observer.upgrade() {
                observer.borrow_mut().on_connection_changed(connection_type);
            }
        }
    }

    fn setup(
        sync_answer: Option<ConnectionType>,
    ) -> (
        Rc<RefCell<FakeTracker>>,
        NetworkStatusListenerImpl,
        Rc<RefCell<RecordingObserver>>,
    ) {
        let tracker = Rc::new(RefCell::new(FakeTracker {
            sync_answer,
            ..FakeTracker::default()
        }));
        let shared: Rc<RefCell<dyn NetworkConnectionTracker>> = tracker.clone();
        let listener = NetworkStatusListenerImpl::new(shared);
        (
            tracker,
            listener,
            Rc::new(RefCell::new(RecordingObserver::default())),
        )
    }

    #[test]
    fn starts_unknown() {
        let (_tracker, listener, _observer) = setup(None);
        assert_eq!(listener.get_connection_type(), ConnectionType::Unknown);
    }

    #[test]
    fn synchronous_answer_is_delivered_during_start() {
        let (tracker, mut listener, observer) = setup(Some(ConnectionType::Wifi));
        let shared: Rc<RefCell<dyn Observer>> = observer.clone();
        listener.start(Rc::downgrade(&shared));

        assert_eq!(listener.get_connection_type(), ConnectionType::Wifi);
        assert_eq!(observer.borrow().ready, vec![ConnectionType::Wifi]);
        assert!(observer.borrow().changed.is_empty());
        assert_eq!(tracker.borrow().observers.len(), 1);
        assert_eq!(tracker.borrow().get_calls, 1);
    }

    #[test]
    fn asynchronous_answer_arrives_through_the_callback() {
        let (tracker, mut listener, observer) = setup(None);
        let shared: Rc<RefCell<dyn Observer>> = observer.clone();
        listener.start(Rc::downgrade(&shared));
        assert!(observer.borrow().ready.is_empty());

        let callback = tracker.borrow_mut().pending.take();
        let callback = callback.expect("the tracker kept the callback");
        callback(ConnectionType::Ethernet);

        assert_eq!(listener.get_connection_type(), ConnectionType::Ethernet);
        assert_eq!(observer.borrow().ready, vec![ConnectionType::Ethernet]);
    }

    #[test]
    fn changes_reach_the_observer_and_update_the_type() {
        let (tracker, mut listener, observer) = setup(Some(ConnectionType::Wifi));
        let shared: Rc<RefCell<dyn Observer>> = observer.clone();
        listener.start(Rc::downgrade(&shared));

        notify(&tracker, ConnectionType::Cellular2G);

        assert_eq!(listener.get_connection_type(), ConnectionType::Cellular2G);
        assert_eq!(observer.borrow().changed, vec![ConnectionType::Cellular2G]);
        assert_eq!(observer.borrow().ready, vec![ConnectionType::Wifi]);
    }

    #[test]
    fn stop_removes_the_tracker_observer_and_the_observer() {
        let (tracker, mut listener, observer) = setup(Some(ConnectionType::Wifi));
        let shared: Rc<RefCell<dyn Observer>> = observer.clone();
        listener.start(Rc::downgrade(&shared));
        listener.stop();
        assert!(tracker.borrow().observers.is_empty());

        notify(&tracker, ConnectionType::Cellular2G);
        assert!(observer.borrow().changed.is_empty());
    }

    #[test]
    fn dropped_listener_does_not_keep_the_observer_alive() {
        let (tracker, listener, observer) = setup(None);
        let shared: Rc<RefCell<dyn Observer>> = observer.clone();
        let mut listener = listener;
        listener.start(Rc::downgrade(&shared));
        drop(listener);
        notify(&tracker, ConnectionType::Wifi);
        assert!(observer.borrow().changed.is_empty());
    }
}
