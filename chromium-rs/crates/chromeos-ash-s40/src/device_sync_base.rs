// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/device_sync_base.{h,cc}`.
//!
//! The C++ class implements only `AddObserver` of `mojom::DeviceSync`, and its
//! derived classes implement the rest. In Rust, the receivers are bound to
//! the derived object's `Rc<dyn DeviceSync>`, which the caller passes to
//! [`DeviceSyncBase::bind_receiver`]. The `Shutdown()` hook is a closure given
//! to [`DeviceSyncBase::new`].
//!
//! The disconnect handler holds only a `Weak` reference to the receiver set, so
//! the set does not keep itself alive.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet, RemoteSet};
use chromium_mojom::chromeos::ash::services::device_sync::public::mojom::device_sync::{
    DeviceSync, DeviceSyncObserver,
};

/// Base DeviceSync implementation.
pub struct DeviceSyncBase {
    observers: RemoteSet<dyn DeviceSyncObserver>,
    receivers: Rc<ReceiverSet<dyn DeviceSync>>,
}

impl DeviceSyncBase {
    /// `DeviceSyncBase()`, with `shutdown` as the derived class's `Shutdown()`.
    pub fn new(shutdown: Box<dyn FnMut()>) -> Self {
        let receivers: Rc<ReceiverSet<dyn DeviceSync>> = Rc::new(ReceiverSet::default());
        let shutdown = Rc::new(RefCell::new(shutdown));
        let weak_receivers: Weak<ReceiverSet<dyn DeviceSync>> = Rc::downgrade(&receivers);
        let shutdown_for_handler = Rc::clone(&shutdown);
        receivers.set_disconnect_handler(move |_id| {
            Self::on_disconnection(&weak_receivers, &shutdown_for_handler);
        });
        Self {
            observers: RemoteSet::default(),
            receivers,
        }
    }

    /// `DeviceSyncBase::AddObserver()`: adds the observer, then runs the
    /// callback.
    pub fn add_observer(
        &self,
        observer: PendingRemote<dyn DeviceSyncObserver>,
        callback: Box<dyn FnOnce()>,
    ) {
        self.observers.add(observer);
        callback();
    }

    /// `DeviceSyncBase::BindReceiver()`. `target` is the derived object that
    /// implements the interface, as `this` is in the C++.
    pub fn bind_receiver(
        &self,
        target: Rc<dyn DeviceSync>,
        receiver: PendingReceiver<dyn DeviceSync>,
    ) {
        self.receivers.add(target, receiver);
    }

    /// `DeviceSyncBase::CloseAllReceivers()`.
    pub fn close_all_receivers(&self) {
        self.receivers.clear();
    }

    /// `DeviceSyncBase::NotifyOnEnrollmentFinished()`.
    pub fn notify_on_enrollment_finished(&self) {
        self.observers
            .call_all(|observer| observer.on_enrollment_finished());
    }

    /// `DeviceSyncBase::NotifyOnNewDevicesSynced()`.
    pub fn notify_on_new_devices_synced(&self) {
        self.observers
            .call_all(|observer| observer.on_new_devices_synced());
    }

    /// `DeviceSyncBase::OnDisconnection()`: shuts down when no client is left.
    fn on_disconnection(
        receivers: &Weak<ReceiverSet<dyn DeviceSync>>,
        shutdown: &Rc<RefCell<Box<dyn FnMut()>>>,
    ) {
        let no_receivers_left = receivers
            .upgrade()
            .is_none_or(|receivers| receivers.is_empty());
        if no_receivers_left {
            (shutdown.borrow_mut())();
        }
    }
}
