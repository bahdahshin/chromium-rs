// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/pending_ble_connection_request_base.h`.
//!
//! A BLE request also observes the Bluetooth adapter. When the adapter is
//! turned off or removed, the request gives up.
//!
//! Differences from the C++:
//!
//! - `device::BluetoothAdapter` is the trait [`BluetoothAdapter`], with the two
//!   calls that the request makes. The C++ `scoped_refptr` is an `Rc`.
//! - The observer callbacks do not get the adapter, so the C++ `DCHECK_EQ` of
//!   the adapter is not made.

use std::rc::{Rc, Weak};

use chromeos_ash_s43::connection_priority::ConnectionPriority;
use chromeos_ash_s43::pending_connection_request_delegate::PendingConnectionRequestDelegate;
use chromeos_ash_s44::client_connection_parameters_impl::ClientConnectionParametersImpl;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionAttemptFailureReason;

use crate::pending_connection_request_base::{PendingConnectionRequestBase, Shared};

/// `device::BluetoothAdapter::Observer`, the two callbacks that the request
/// uses.
pub trait BluetoothAdapterObserver {
    /// `AdapterPoweredChanged`.
    fn adapter_powered_changed(&self, powered: bool);
    /// `AdapterPresentChanged`.
    fn adapter_present_changed(&self, present: bool);
}

/// `device::BluetoothAdapter`, with the calls that the request makes on it.
pub trait BluetoothAdapter {
    /// `AddObserver`.
    fn add_observer(&self, observer: Rc<dyn BluetoothAdapterObserver>);
    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothAdapterObserver>);
}

/// The observer of the adapter. It holds a `Weak` reference to the request.
struct AdapterObserver {
    shared: Weak<Shared>,
}

impl BluetoothAdapterObserver for AdapterObserver {
    /// `AdapterPoweredChanged`: gives up when the adapter is turned off.
    fn adapter_powered_changed(&self, powered: bool) {
        if powered {
            return;
        }
        if let Some(shared) = self.shared.upgrade() {
            shared.stop_request_due_to_connection_failures(
                ConnectionAttemptFailureReason::ADAPTER_DISABLED,
            );
        }
    }

    /// `AdapterPresentChanged`: gives up when the adapter is removed.
    fn adapter_present_changed(&self, present: bool) {
        if present {
            return;
        }
        if let Some(shared) = self.shared.upgrade() {
            shared.stop_request_due_to_connection_failures(
                ConnectionAttemptFailureReason::ADAPTER_NOT_PRESENT,
            );
        }
    }
}

/// `PendingBleConnectionRequestBase`, without the failure type.
pub struct PendingBleConnectionRequestBase {
    base: PendingConnectionRequestBase,
    bluetooth_adapter: Rc<dyn BluetoothAdapter>,
    adapter_observer: Rc<dyn BluetoothAdapterObserver>,
}

impl PendingBleConnectionRequestBase {
    /// The constructor. It observes `bluetooth_adapter`.
    pub fn new(
        client_connection_parameters: Box<ClientConnectionParametersImpl>,
        connection_priority: ConnectionPriority,
        delegate: Weak<dyn PendingConnectionRequestDelegate>,
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
    ) -> Self {
        let base = PendingConnectionRequestBase::new(
            client_connection_parameters,
            connection_priority,
            delegate,
        );
        let adapter_observer: Rc<dyn BluetoothAdapterObserver> = Rc::new(AdapterObserver {
            shared: Rc::downgrade(base.shared()),
        });
        bluetooth_adapter.add_observer(Rc::clone(&adapter_observer));
        Self {
            base,
            bluetooth_adapter,
            adapter_observer,
        }
    }

    /// The state that the request shares with its derived classes.
    pub fn base(&self) -> &PendingConnectionRequestBase {
        &self.base
    }
}

impl Drop for PendingBleConnectionRequestBase {
    /// Stops observing the adapter, as the destructor of the C++ observation does.
    fn drop(&mut self) {
        self.bluetooth_adapter
            .remove_observer(&self.adapter_observer);
    }
}

#[cfg(test)]
mod tests;
