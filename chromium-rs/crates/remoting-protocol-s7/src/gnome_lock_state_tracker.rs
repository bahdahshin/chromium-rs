// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gnome_lock_state_tracker.{h,cc}`.
//!
//! The tracker reads the Caps Lock and Num Lock states of a GNOME Mutter
//! remote desktop session, and follows the `PropertiesChanged` signal of that
//! session. The D-Bus calls are the trait [`GnomeSessionBus`]. Its
//! implementation for [`GDBusConnectionRef`] is the production path.
//!
//! Differences from the C++:
//! - The errors of the property reads are dropped, and the state keeps its
//!   value. The C++ logs them with `LOG(ERROR)`, and logging is left out.
//! - The C++ `DCHECK(connection_.is_initialized())` is not made. The port's
//!   connection is the trait, and the caller gives one that is set up.
//! - The `Get` and `PropertiesChanged` callbacks keep a `Weak` to the state,
//!   as the C++ callbacks keep a `WeakPtr` to the tracker.
//! - `OnPropertiesChanged` checks the interface name of the signal, and then
//!   reads each property it needs. It does not first check the type of the
//!   whole signal body.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use remoting_base_s1::loggable::Loggable;
use remoting_host_s2::linux::dbus_interfaces::org_freedesktop_dbus_properties::properties_changed;
use remoting_host_s4::linux::gvariant_ref::{Boxed, GVariantRef, ObjectPath, ObjectPathCStr};
use remoting_host_s5::linux::lock_state_tracker::LockStateTracker;
use remoting_host_s7::linux::dbus_interfaces::org_gnome_mutter_remote_desktop::session::{
    CapsLockState, NumLockState,
};
use remoting_host_s9::linux::gdbus_connection_ref::{
    CallOptions, GDBusConnectionRef, PropertyTarget,
};

/// The bus name of GNOME Mutter's remote desktop service.
pub const DEFAULT_BUS_NAME: &str = "org.gnome.Mutter.RemoteDesktop";

/// The D-Bus calls that the tracker makes. The C++ class takes a
/// `GDBusConnectionRef`.
pub trait GnomeSessionBus {
    /// Reads the boolean property `property_name` of `interface_name` of the
    /// object `session_path` of `bus_name`. The callback is called once, with
    /// the value or the error.
    fn get_bool_property(
        &self,
        bus_name: &str,
        session_path: &ObjectPath,
        interface_name: &str,
        property_name: &str,
        callback: Box<dyn FnOnce(Result<bool, Loggable>)>,
    );

    /// Subscribes to the `PropertiesChanged` signal of the object
    /// `session_path` of `bus_name`. The callback gets the signal body, of the
    /// type `(sa{sv}as)`. Dropping the returned value cancels the subscription.
    fn subscribe_properties_changed(
        &self,
        bus_name: &str,
        session_path: &ObjectPath,
        callback: Rc<dyn Fn(GVariantRef)>,
    ) -> Result<Box<dyn Any>, Loggable>;
}

impl GnomeSessionBus for GDBusConnectionRef {
    fn get_bool_property(
        &self,
        bus_name: &str,
        session_path: &ObjectPath,
        interface_name: &str,
        property_name: &str,
        callback: Box<dyn FnOnce(Result<bool, Loggable>)>,
    ) {
        let object_path = match ObjectPathCStr::try_from(session_path.value()) {
            Ok(object_path) => object_path,
            Err(error) => {
                callback(Err(error));
                return;
            }
        };
        self.get_property::<bool>(
            PropertyTarget {
                bus_name: Some(bus_name),
                object_path,
                interface_name,
                property_name,
            },
            callback,
            CallOptions::default(),
        );
    }

    fn subscribe_properties_changed(
        &self,
        bus_name: &str,
        session_path: &ObjectPath,
        callback: Rc<dyn Fn(GVariantRef)>,
    ) -> Result<Box<dyn Any>, Loggable> {
        let object_path = ObjectPathCStr::try_from(session_path.value())?;
        let subscription = self.signal_subscribe::<GVariantRef>(
            Some(bus_name),
            Some(object_path),
            Some(properties_changed::INTERFACE_NAME),
            Some(properties_changed::SIGNAL_NAME),
            callback,
        );
        Ok(subscription)
    }
}

/// The lock states, which the callbacks change.
#[derive(Default)]
struct LockState {
    caps_lock_state: bool,
    num_lock_state: bool,
}

/// `GnomeLockStateTracker`: tracks the Caps Lock and Num Lock states of a
/// GNOME remote desktop session.
pub struct GnomeLockStateTracker<B: GnomeSessionBus> {
    bus: B,
    session_path: ObjectPath,
    bus_name: String,
    state: Rc<RefCell<LockState>>,
    properties_changed_subscription: Option<Box<dyn Any>>,
}

impl<B: GnomeSessionBus> GnomeLockStateTracker<B> {
    /// Creates a tracker for the session `session_path` of the default bus
    /// name.
    pub fn new(bus: B, session_path: ObjectPath) -> Self {
        Self::new_with_bus_name(bus, session_path, DEFAULT_BUS_NAME)
    }

    /// Creates a tracker for the session `session_path` of `bus_name`. The
    /// C++ class takes this name only for its tests.
    pub fn new_with_bus_name(bus: B, session_path: ObjectPath, bus_name: &str) -> Self {
        debug_assert!(!session_path.value().is_empty());
        Self {
            bus,
            session_path,
            bus_name: bus_name.to_owned(),
            state: Rc::new(RefCell::new(LockState::default())),
            properties_changed_subscription: None,
        }
    }
}

/// `OnGotCapsLockState()`.
fn on_got_caps_lock_state(state: &RefCell<LockState>, result: Result<bool, Loggable>) {
    if let Ok(value) = result {
        state.borrow_mut().caps_lock_state = value;
    }
}

/// `OnGotNumLockState()`.
fn on_got_num_lock_state(state: &RefCell<LockState>, result: Result<bool, Loggable>) {
    if let Ok(value) = result {
        state.borrow_mut().num_lock_state = value;
    }
}

/// `OnPropertiesChanged()`. `properties` is the signal body, `(s, a{sv}, as)`.
fn on_properties_changed(state: &RefCell<LockState>, properties: &GVariantRef) {
    let Some(interface_name) = properties
        .get(0)
        .and_then(|name| name.string_view().map(str::to_owned))
    else {
        return;
    };
    if interface_name != CapsLockState::INTERFACE_NAME {
        return;
    }
    let Some(changed_properties) = properties.get(1) else {
        return;
    };
    if let Some(caps_lock) = changed_properties.look_up(&CapsLockState::PROPERTY_NAME) {
        if let Ok(unboxed) = caps_lock.into_value::<Boxed<bool>>() {
            state.borrow_mut().caps_lock_state = unboxed.value;
        }
    }
    if let Some(num_lock) = changed_properties.look_up(&NumLockState::PROPERTY_NAME) {
        if let Ok(unboxed) = num_lock.into_value::<Boxed<bool>>() {
            state.borrow_mut().num_lock_state = unboxed.value;
        }
    }
}

impl<B: GnomeSessionBus> LockStateTracker for GnomeLockStateTracker<B> {
    fn start(&mut self) {
        let weak: Weak<RefCell<LockState>> = Rc::downgrade(&self.state);
        let caps_weak = weak.clone();
        self.bus.get_bool_property(
            &self.bus_name,
            &self.session_path,
            CapsLockState::INTERFACE_NAME,
            CapsLockState::PROPERTY_NAME,
            Box::new(move |result: Result<bool, Loggable>| {
                if let Some(state) = caps_weak.upgrade() {
                    on_got_caps_lock_state(&state, result);
                }
            }),
        );
        let num_weak = weak.clone();
        self.bus.get_bool_property(
            &self.bus_name,
            &self.session_path,
            NumLockState::INTERFACE_NAME,
            NumLockState::PROPERTY_NAME,
            Box::new(move |result: Result<bool, Loggable>| {
                if let Some(state) = num_weak.upgrade() {
                    on_got_num_lock_state(&state, result);
                }
            }),
        );
        let callback: Rc<dyn Fn(GVariantRef)> = Rc::new(move |properties: GVariantRef| {
            if let Some(state) = weak.upgrade() {
                on_properties_changed(&state, &properties);
            }
        });
        // The subscription replaces the previous one, which is dropped and
        // cancelled. A session path that is not valid subscribes to nothing.
        self.properties_changed_subscription = self
            .bus
            .subscribe_properties_changed(&self.bus_name, &self.session_path, callback)
            .ok();
    }

    fn get_caps_lock_state(&self) -> bool {
        self.state.borrow().caps_lock_state
    }

    fn get_num_lock_state(&self) -> bool {
        self.state.borrow().num_lock_state
    }

    fn set_expected_caps_lock_state(&mut self, state: bool) {
        self.state.borrow_mut().caps_lock_state = state;
    }

    fn set_expected_num_lock_state(&mut self, state: bool) {
        self.state.borrow_mut().num_lock_state = state;
    }
}

#[cfg(test)]
mod tests;
