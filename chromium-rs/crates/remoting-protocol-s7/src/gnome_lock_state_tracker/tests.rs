// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `gnome_lock_state_tracker`, ported from
//! `gnome_lock_state_tracker_unittest.cc`.
//!
//! The C++ test runs a mock D-Bus service on a thread. The fake here answers
//! the property reads and sends the signals when the test asks, in place of
//! the service.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use remoting_base_s1::loggable::Loggable;
use remoting_host_s4::linux::gvariant_ref::{gvariant_from, Boxed, GVariantRef, ObjectPath};
use remoting_host_s5::linux::lock_state_tracker::LockStateTracker;

use super::{GnomeLockStateTracker, GnomeSessionBus};

const SESSION_PATH: &str = "/org/gnome/Mutter/RemoteDesktop/Session/Dummy";
const SERVICE_NAME: &str = "org.gnome.Mutter.RemoteDesktop.Test";
const SESSION_INTERFACE: &str = "org.gnome.Mutter.RemoteDesktop.Session";

fn session_path() -> ObjectPath {
    ObjectPath::try_from_string(SESSION_PATH.to_owned()).expect("the session path is valid")
}

/// A property read that is waiting for its reply.
struct PendingGet {
    bus_name: String,
    interface_name: String,
    property_name: String,
    callback: Box<dyn FnOnce(Result<bool, Loggable>)>,
}

/// A subscriber of the `PropertiesChanged` signal.
type Subscriber = Rc<dyn Fn(GVariantRef)>;

/// The fake of the D-Bus session. It holds the state of the service, the
/// reads that wait for their reply, and the signal subscribers.
#[derive(Default)]
struct FakeBus {
    caps_lock: bool,
    num_lock: bool,
    pending: RefCell<Vec<PendingGet>>,
    subscribers: RefCell<Vec<Subscriber>>,
}

impl FakeBus {
    /// Replies to every pending property read with the state of the service.
    /// The reads must be for the service and for both properties.
    fn answer_pending_gets(&self) {
        let pending = std::mem::take(&mut *self.pending.borrow_mut());
        assert_eq!(pending.len(), 2);
        for get in pending {
            assert_eq!(get.bus_name, SERVICE_NAME);
            assert_eq!(get.interface_name, SESSION_INTERFACE);
            let value = match get.property_name.as_str() {
                "CapsLockState" => self.caps_lock,
                "NumLockState" => self.num_lock,
                other => panic!("unexpected property: {other}"),
            };
            (get.callback)(Ok(value));
        }
    }

    /// Sends the `PropertiesChanged` signal of the session, with the given
    /// Caps Lock and Num Lock states.
    fn send_properties_changed(&self, caps_lock: bool, num_lock: bool) {
        let mut changed = BTreeMap::new();
        changed.insert("CapsLockState", Boxed { value: caps_lock });
        changed.insert("NumLockState", Boxed { value: num_lock });
        let invalidated: Vec<String> = Vec::new();
        let body = gvariant_from(&(SESSION_INTERFACE, changed, invalidated))
            .expect("the signal body is valid");
        let subscribers: Vec<Subscriber> = self.subscribers.borrow().clone();
        for subscriber in subscribers {
            subscriber(body.clone());
        }
    }
}

impl GnomeSessionBus for Rc<FakeBus> {
    fn get_bool_property(
        &self,
        bus_name: &str,
        _session_path: &ObjectPath,
        interface_name: &str,
        property_name: &str,
        callback: Box<dyn FnOnce(Result<bool, Loggable>)>,
    ) {
        self.pending.borrow_mut().push(PendingGet {
            bus_name: bus_name.to_owned(),
            interface_name: interface_name.to_owned(),
            property_name: property_name.to_owned(),
            callback,
        });
    }

    fn subscribe_properties_changed(
        &self,
        bus_name: &str,
        _session_path: &ObjectPath,
        callback: Subscriber,
    ) -> Result<Box<dyn Any>, Loggable> {
        assert_eq!(bus_name, SERVICE_NAME);
        self.subscribers.borrow_mut().push(callback);
        Ok(Box::new(()))
    }
}

#[test]
fn initial_state_and_property_changes() {
    let bus = Rc::new(FakeBus {
        caps_lock: true,
        num_lock: true,
        ..FakeBus::default()
    });
    let mut tracker =
        GnomeLockStateTracker::new_with_bus_name(Rc::clone(&bus), session_path(), SERVICE_NAME);
    tracker.start();

    // The service answers the reads after Start(), so the states are not
    // known until then.
    assert!(!tracker.get_caps_lock_state());
    assert!(!tracker.get_num_lock_state());
    bus.answer_pending_gets();
    assert!(tracker.get_caps_lock_state());
    assert!(tracker.get_num_lock_state());

    // Test setting expected states locally.
    tracker.set_expected_caps_lock_state(false);
    tracker.set_expected_num_lock_state(false);
    assert!(!tracker.get_caps_lock_state());
    assert!(!tracker.get_num_lock_state());

    // Test PropertiesChanged signal propagation.
    bus.send_properties_changed(true, true);
    assert!(tracker.get_caps_lock_state());
    assert!(tracker.get_num_lock_state());
}
