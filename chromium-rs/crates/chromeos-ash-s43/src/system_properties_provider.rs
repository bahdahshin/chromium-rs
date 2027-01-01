// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/bluetooth_config/system_properties_provider.{h,cc}`.
//!
//! The C++ class is a base class: the derived class reports the system state,
//! the modification state and the paired devices. Here the derived type
//! implements [`SystemPropertiesProvider`] and keeps a
//! [`SystemPropertiesProviderBase`], which holds the observers.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::chromeos::ash::services::bluetooth_config::public::mojom::cros_bluetooth_config::{
    BluetoothModificationState, BluetoothSystemProperties, BluetoothSystemState,
    PairedBluetoothDeviceProperties, SystemPropertiesObserver,
};

/// The observers, by their element ID. As in `mojo::RemoteSet`, an observer is
/// removed when its pipe closes.
type Observers = BTreeMap<u64, Remote<dyn SystemPropertiesObserver>>;

/// The observers of a system properties provider.
pub struct SystemPropertiesProviderBase {
    observers: Rc<RefCell<Observers>>,
    next_id: Cell<u64>,
}

impl Default for SystemPropertiesProviderBase {
    fn default() -> Self {
        Self {
            observers: Rc::new(RefCell::new(BTreeMap::new())),
            next_id: Cell::new(1),
        }
    }
}

impl SystemPropertiesProviderBase {
    /// Creates a base with no observers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `observer` and returns its ID. The ID of the first observer is 1, as
    /// the C++ `RemoteSetElementId`.
    pub fn add_observer(&self, observer: PendingRemote<dyn SystemPropertiesObserver>) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        let remote = observer.bind();
        let observers = Rc::downgrade(&self.observers);
        remote.set_disconnect_handler(move || {
            if let Some(observers) = Weak::upgrade(&observers) {
                // The entry is taken out before it is dropped, so that the drop
                // does not run while the map is borrowed.
                let removed = observers.borrow_mut().remove(&id);
                drop(removed);
            }
        });
        self.observers.borrow_mut().insert(id, remote);
        id
    }

    /// `NotifyObserver()` for the observer `id`: sends `properties` to it.
    pub fn notify_observer(&self, id: u64, properties: BluetoothSystemProperties) {
        if let Some(remote) = self.observers.borrow().get(&id) {
            remote.call(move |observer| observer.on_properties_updated(properties));
        }
    }

    /// Sends a copy of `properties` to each observer.
    pub fn notify_all_observers(&self, properties: &BluetoothSystemProperties) {
        for remote in self.observers.borrow().values() {
            let properties = properties.clone();
            remote.call(move |observer| observer.on_properties_updated(properties));
        }
    }
}

/// `SystemPropertiesProvider`.
pub trait SystemPropertiesProvider {
    /// The observers of this provider.
    fn base(&self) -> &SystemPropertiesProviderBase;

    /// `ComputeSystemState()`.
    fn compute_system_state(&self) -> BluetoothSystemState;

    /// `ComputeModificationState()`.
    fn compute_modification_state(&self) -> BluetoothModificationState;

    /// `GetPairedDevices()`.
    fn get_paired_devices(&self) -> Vec<PairedBluetoothDeviceProperties>;

    /// `Observe()`: adds `observer`. It is told the current properties at once, and
    /// again each time they change.
    fn observe(&self, observer: PendingRemote<dyn SystemPropertiesObserver>) {
        let base = self.base();
        let id = base.add_observer(observer);
        let properties = generate_properties(self);
        base.notify_observer(id, properties);
    }

    /// `NotifyPropertiesChanged()`: called by implementers when a property
    /// changes. It sends the current properties to each observer.
    fn notify_properties_changed(&self) {
        let properties = generate_properties(self);
        self.base().notify_all_observers(&properties);
    }

    /// `FlushForTesting()`: runs the calls that wait for the observers on `queue`.
    fn flush_for_testing(&self, queue: &TaskQueue) {
        queue.run_until_idle();
    }
}

/// `GenerateProperties()`: the properties that the observers get.
fn generate_properties<P: SystemPropertiesProvider + ?Sized>(
    provider: &P,
) -> BluetoothSystemProperties {
    BluetoothSystemProperties {
        system_state: provider.compute_system_state(),
        modification_state: provider.compute_modification_state(),
        paired_devices: provider.get_paired_devices(),
    }
}
