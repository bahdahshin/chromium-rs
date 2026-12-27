// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_gatt_notify_session.h` and `.cc`.
//!
//! A session keeps a characteristic sending notifications. It is made by
//! [`BluetoothRemoteGattCharacteristic`](crate::bluetooth_remote_gatt_characteristic)
//! and stops it when it is stopped or dropped.

use std::cell::Cell;

use chromium_base::task::TaskQueue;

use crate::bluetooth_remote_gatt_characteristic::WeakBluetoothRemoteGattCharacteristic;

/// `BluetoothGattNotifySession::Id`: `base::IdTypeU64`. The value zero is the
/// invalid value, and no session has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(u64);

impl Id {
    /// `IdType::GetUnsafeValue`: the number of the id.
    pub const fn get_unsafe_value(self) -> u64 {
        self.0
    }
}

thread_local! {
    /// `static Id::Generator generator` of `GetNextId()`. The C++ generator is
    /// process-wide. Here each thread has its own, so that tests running on
    /// several threads do not share it. The first id is 1, as in C++.
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
}

/// `BluetoothGattNotifySession::GetNextId()`.
fn get_next_id() -> Id {
    NEXT_ID.with(|next| {
        let id = next.get();
        // The counter would need 2^64 sessions on one thread to wrap around.
        next.set(id.wrapping_add(1));
        Id(id)
    })
}

/// `device::BluetoothGattNotifySession`.
///
/// The destructor stops the session, as the C++ destructor does.
pub struct BluetoothGattNotifySession {
    /// The associated characteristic.
    characteristic: WeakBluetoothRemoteGattCharacteristic,
    /// The identifier of the characteristic. It is kept after the
    /// characteristic is deleted.
    characteristic_id: String,
    active: bool,
    unique_id: Id,
    /// The queue on which `stop` posts its callback when the characteristic
    /// is gone. The C++ code posts to the current default task runner.
    queue: TaskQueue,
}

impl BluetoothGattNotifySession {
    /// The constructor. The identifier is read from the characteristic when
    /// the session is made, as in C++; the characteristic must be alive then.
    pub fn new(characteristic: WeakBluetoothRemoteGattCharacteristic, queue: TaskQueue) -> Self {
        let characteristic_id = characteristic.upgrade().map_or_else(String::new, |c| {
            use device_bluetooth_s1::bluetooth_gatt_characteristic::BluetoothGattCharacteristic;
            c.get_identifier()
        });
        Self {
            characteristic,
            characteristic_id,
            active: true,
            unique_id: get_next_id(),
            queue,
        }
    }

    /// `unique_id()`: the id of this session.
    pub fn unique_id(&self) -> Id {
        self.unique_id
    }

    /// `GetCharacteristicIdentifier()`: the identifier of the associated
    /// characteristic. It is still returned after the characteristic is
    /// deleted.
    pub fn get_characteristic_identifier(&self) -> String {
        self.characteristic_id.clone()
    }

    /// `GetCharacteristic()`: the associated characteristic, or `None` when
    /// it has been deleted. The C++ returns a null pointer then.
    pub fn get_characteristic(
        &self,
    ) -> Option<crate::bluetooth_remote_gatt_characteristic::BluetoothRemoteGattCharacteristic>
    {
        self.characteristic.upgrade()
    }

    /// `IsActive()`: true while the session has not been stopped and the
    /// characteristic is still notifying. Sessions are active from their
    /// creation until they are stopped, or until the remote device disconnects.
    pub fn is_active(&self) -> bool {
        self.active
            && self
                .characteristic
                .upgrade()
                .is_some_and(|c| c.is_notifying())
    }

    /// `Stop(callback)`: stops this session and runs `callback` when that is
    /// done. Value updates of the characteristic may go on, since they are
    /// shared by the sessions of a characteristic.
    pub fn stop(&mut self, callback: Box<dyn FnOnce()>) {
        self.active = false;
        match self.characteristic.upgrade() {
            Some(characteristic) => characteristic.stop_notify_session(self.unique_id, callback),
            // `base::DoNothing()` and the callback of a deleted characteristic
            // are posted, as in C++.
            None => {
                let _ = self.queue.post(callback);
            }
        }
    }
}

impl Drop for BluetoothGattNotifySession {
    /// `~BluetoothGattNotifySession()`: stops the session if it is active.
    fn drop(&mut self) {
        if self.active {
            self.stop(Box::new(|| {}));
        }
    }
}
