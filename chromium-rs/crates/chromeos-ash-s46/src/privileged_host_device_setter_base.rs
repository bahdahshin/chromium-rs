// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/privileged_host_device_setter_base.{h,cc}`.
//!
//! The base of the implementations of `PrivilegedHostDeviceSetter`: it keeps the
//! receivers that are bound to the implementation.
//!
//! The receiver set holds a target that holds a `Weak` of the implementation, and
//! not the implementation itself, so that the implementation does not own the
//! receivers that it owns.

use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::PrivilegedHostDeviceSetter;

/// Forwards the calls of the receivers to the implementation, while it is alive.
struct WeakTarget<T: PrivilegedHostDeviceSetter + 'static>(Weak<T>);

impl<T: PrivilegedHostDeviceSetter + 'static> PrivilegedHostDeviceSetter for WeakTarget<T> {
    fn set_host_device(
        &self,
        instance_id_or_legacy_device_id: String,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        match self.0.upgrade() {
            Some(setter) => setter.set_host_device(instance_id_or_legacy_device_id, callback),
            // The implementation is gone, so the call is dropped, and so is
            // the callback: its reply is never sent, as with a closed pipe.
            None => drop(callback),
        }
    }
}

/// `ash::multidevice_setup::PrivilegedHostDeviceSetterBase`.
#[derive(Default)]
pub struct PrivilegedHostDeviceSetterBase {
    receivers: ReceiverSet<dyn PrivilegedHostDeviceSetter>,
}

impl PrivilegedHostDeviceSetterBase {
    /// The constructor of the base class: it has no receivers yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// `BindReceiver`: binds `receiver` to the implementation `this`.
    pub fn bind_receiver<T: PrivilegedHostDeviceSetter + 'static>(
        &self,
        this: &Rc<T>,
        receiver: PendingReceiver<dyn PrivilegedHostDeviceSetter>,
    ) {
        let target: Rc<dyn PrivilegedHostDeviceSetter> = Rc::new(WeakTarget(Rc::downgrade(this)));
        self.receivers.add(target, receiver);
    }
}
