// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/bluetooth_config/bluetooth_device_status_notifier.{h,cc}`.
//!
//! The Mojo `RemoteSet` of the C++ class is `chromium_mojom::bindings::RemoteSet`.
//! The `BLUETOOTH_LOG` lines are not ported.

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingRemote, RemoteSet};
use chromium_mojom::chromeos::ash::services::bluetooth_config::public::mojom::cros_bluetooth_config::{
    BluetoothDeviceStatusObserver, PairedBluetoothDeviceProperties,
};

/// `bluetooth_config::BluetoothDeviceStatusNotifier`: notifies all listeners of
/// changes in device status. Status changes include a newly paired device,
/// connection and disconnection.
#[derive(Default)]
pub struct BluetoothDeviceStatusNotifier {
    observers: RemoteSet<dyn BluetoothDeviceStatusObserver>,
}

impl BluetoothDeviceStatusNotifier {
    /// `ObserveDeviceStatusChanges`: adds an observer of Bluetooth device status,
    /// which is notified each time the status changes. To stop observing, the
    /// client drops the receiver of the pipe.
    pub fn observe_device_status_changes(
        &self,
        observer: PendingRemote<dyn BluetoothDeviceStatusObserver>,
    ) {
        self.observers.add(observer);
    }

    /// `NotifyDeviceNewlyPaired`: notifies all observers for a device that is
    /// newly paired.
    pub fn notify_device_newly_paired(&self, device: &PairedBluetoothDeviceProperties) {
        let device = device.clone();
        self.observers
            .call_all(move |observer| observer.on_device_paired(device.clone()));
    }

    /// `NotifyDeviceNewlyConnected`: notifies all observers for a device that is
    /// connected.
    pub fn notify_device_newly_connected(&self, device: &PairedBluetoothDeviceProperties) {
        let device = device.clone();
        self.observers
            .call_all(move |observer| observer.on_device_connected(device.clone()));
    }

    /// `NotifyDeviceNewlyDisconnected`: notifies all observers for a device that is
    /// disconnected.
    pub fn notify_device_newly_disconnected(&self, device: &PairedBluetoothDeviceProperties) {
        let device = device.clone();
        self.observers
            .call_all(move |observer| observer.on_device_disconnected(device.clone()));
    }

    /// `FlushForTesting`: runs the queued Mojo messages of `queue` until none is
    /// left. The calls of the remotes are posted to the queue of their pipe.
    pub fn flush_for_testing(&self, queue: &TaskQueue) {
        queue.run_until_idle();
    }
}
