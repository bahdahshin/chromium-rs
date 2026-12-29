// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_bluetooth_telephony_client.{h,cc}`.
//!
//! `FlossBluetoothTelephonyClient` is a D-Bus client that talks to the Floss
//! daemon for telephony operations. It is managed by the client bundle and is
//! initialized with an adapter.

use std::rc::Rc;

use components_update_client_s1::version::Version;
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::transport::Transport;
use device_bluetooth_s3::floss_dbus_client::{
    bluetooth_telephony, FlossDBusClient, FlossDBusClientInit, ResponseCallback, Void,
    BLUETOOTH_TELEPHONY_INTERFACE,
};

/// `floss::FlossBluetoothTelephonyClient`.
pub struct FlossBluetoothTelephonyClient<T: Transport> {
    /// The `FlossDBusClient` base: the API version.
    base: FlossDBusClient,
    /// `bus_`: the bus that the client was initialized with. The bus is
    /// managed by `FlossDBusManager`, and the client keeps a handle to it.
    bus: Option<Rc<Bus<T>>>,
    /// `bluetooth_telephony_adapter_path_`: the path that the calls use.
    bluetooth_telephony_adapter_path: ObjectPath,
    /// `service_name_`: the service that implements the interface.
    service_name: String,
}

impl<T: Transport> FlossBluetoothTelephonyClient<T> {
    /// `FlossBluetoothTelephonyClient::Create()`. The C++ returns a
    /// `unique_ptr`, and the Rust value is returned by value.
    pub fn create() -> Self {
        Self::new()
    }

    /// `FlossBluetoothTelephonyClient()`. The client is not initialized until
    /// [`FlossDBusClientInit::init`] is called.
    pub fn new() -> Self {
        Self {
            base: FlossDBusClient::new(),
            bus: None,
            bluetooth_telephony_adapter_path: ObjectPath::new(""),
            service_name: String::new(),
        }
    }

    /// The API version that `init` stored.
    pub fn version(&self) -> &Version {
        &self.base.version
    }

    /// `SetPhoneOpsEnabled`: enables Bluetooth telephony in Floss. The
    /// callback gets the reply of the method call.
    pub fn set_phone_ops_enabled(&self, callback: ResponseCallback<Void>, enabled: bool) {
        self.base.call_method::<T, Void, (bool,)>(
            callback,
            self.bus.as_ref(),
            &self.service_name,
            BLUETOOTH_TELEPHONY_INTERFACE,
            &self.bluetooth_telephony_adapter_path,
            bluetooth_telephony::SET_PHONE_OPS_ENABLED,
            (enabled,),
        );
    }
}

impl<T: Transport> Default for FlossBluetoothTelephonyClient<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> FlossDBusClientInit<T> for FlossBluetoothTelephonyClient<T> {
    /// `Init(bus, service_name, adapter_index, version, on_ready)`.
    ///
    /// The C++ checks the object proxy for null. The Rust bus returns an
    /// object proxy for every name and path, so that check is not reached here.
    /// Without a bus, this returns without running `on_ready`.
    fn init(
        &mut self,
        bus: Option<&Rc<Bus<T>>>,
        bluetooth_service_name: &str,
        adapter_index: i32,
        version: Version,
        on_ready: Box<dyn FnOnce()>,
    ) {
        let Some(bus) = bus else {
            return;
        };
        self.bus = Some(Rc::clone(bus));
        self.service_name = bluetooth_service_name.to_string();
        self.bluetooth_telephony_adapter_path =
            FlossDBusClient::generate_bluetooth_telephony_path(adapter_index);
        self.base.version = version;

        let _object_proxy =
            bus.get_object_proxy(&self.service_name, &self.bluetooth_telephony_adapter_path);
        on_ready();
    }
}

#[cfg(test)]
mod fake_dbus;

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use dbus_s2::bus::{Bus, BusType, Options};
    use device_bluetooth_s1::floss::version::get_maximal_supported_version;
    use device_bluetooth_s3::floss_dbus_client::{
        FlossDBusClientInit, BLUETOOTH_TELEPHONY_INTERFACE,
    };

    use super::fake_dbus::{sent_calls, FakeLib};
    use super::FlossBluetoothTelephonyClient;

    /// `FlossBluetoothTelephonyClientTest.SetPhoneOpsEnabled`: one call of
    /// `SetPhoneOpsEnabled` on the object proxy, and its callback runs once.
    ///
    /// The C++ mock calls back at once. Here the reply of the bus is posted to
    /// the origin task runner, so the test runs that queue before it checks the
    /// callback. Without an origin runner the reply would be dropped.
    #[test]
    fn set_phone_ops_enabled() {
        let queue = TaskQueue::default();
        let bus = Bus::<FakeLib>::new(Options {
            bus_type: BusType::System,
            dbus_task_runner: Some(queue.clone()),
            origin_task_runner: Some(queue.clone()),
            ..Default::default()
        });
        let mut client = FlossBluetoothTelephonyClient::<FakeLib>::create();
        let on_ready_count = Rc::new(Cell::new(0));
        let on_ready = on_ready_count.clone();
        client.init(
            Some(&bus),
            BLUETOOTH_TELEPHONY_INTERFACE,
            5,
            get_maximal_supported_version(),
            Box::new(move || on_ready.set(on_ready.get() + 1)),
        );
        assert_eq!(1, on_ready_count.get());

        let callback_count = Rc::new(Cell::new(0));
        assert_eq!(0, callback_count.get());
        let count = callback_count.clone();
        client.set_phone_ops_enabled(Box::new(move |_result| count.set(count.get() + 1)), true);
        queue.run_until_idle();
        assert_eq!(1, callback_count.get());
        // The C++ mock expects the call on the object proxy of the telephony
        // object of the adapter, for the member `SetPhoneOpsEnabled`.
        assert_eq!(
            vec![(
                "/org/chromium/bluetooth/hci5/telephony".to_string(),
                "SetPhoneOpsEnabled".to_string()
            )],
            sent_calls()
        );
    }
}
