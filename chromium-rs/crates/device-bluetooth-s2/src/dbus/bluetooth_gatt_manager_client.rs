// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_gatt_manager_client.h` and `.cc`.
//!
//! The constants of `bluetooth_gatt_manager::` and
//! `bluetooth_object_manager::` come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. The values here are the BlueZ names.
//!
//! The C++ `object_manager_` is null until `Init` runs. Here a missing object
//! manager gives the same reply as a missing object proxy, which the C++ code
//! does not check.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use dbus_s1::message::{MessageWriter, MethodCall};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::object_manager::ObjectManager;
use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;

use crate::dbus::{
    method_reply_callback, ErrorCallback, OnceClosure, BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH,
};

/// `bluetooth_gatt_manager::kBluetoothGattManagerInterface`.
pub const BLUETOOTH_GATT_MANAGER_INTERFACE: &str = "org.bluez.GattManager1";
/// `bluetooth_gatt_manager::kRegisterApplication`.
pub const REGISTER_APPLICATION: &str = "RegisterApplication";
/// `bluetooth_gatt_manager::kUnregisterApplication`.
pub const UNREGISTER_APPLICATION: &str = "UnregisterApplication";

/// `BluetoothGattManagerClient::kNoResponseError`.
pub use crate::dbus::NO_RESPONSE_ERROR;

/// `BluetoothGattManagerClient::kUnknownGattManager`.
pub const UNKNOWN_GATT_MANAGER: &str = "org.chromium.Error.UnknownGattManager";
/// `kNoGattManagerMessage`: the start of the message of `UNKNOWN_GATT_MANAGER`.
const NO_GATT_MANAGER_MESSAGE: &str = "No GATT Manager found: ";

/// `BluetoothGattManagerClient::Options`. It has no fields, as the C++ code
/// does not use the options yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options;

/// `BluetoothGattManagerClient`.
pub trait BluetoothGattManagerClient<T: Transport>: BluezDBusClient<T> {
    /// `RegisterApplication(adapter_object_path, application_path, options,
    /// callback, error_callback)`.
    fn register_application(
        &self,
        adapter_object_path: &ObjectPath,
        application_path: &ObjectPath,
        options: &Options,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `UnregisterApplication(adapter_object_path, application_path, callback,
    /// error_callback)`.
    fn unregister_application(
        &self,
        adapter_object_path: &ObjectPath,
        application_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );
}

/// `BluetoothGattManagerClientImpl`.
pub struct BluetoothGattManagerClientImpl<T: Transport> {
    /// The weak pointer to this client, for the callbacks.
    self_weak: Weak<Self>,
    /// `object_manager_`: set by `init`.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
}

impl<T: Transport + 'static> BluetoothGattManagerClientImpl<T> {
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            object_manager: RefCell::new(None),
        })
    }

    /// `RespondWhenNoProxyAvailable(application_path, error_callback)`.
    fn respond_when_no_proxy_available(
        application_path: &ObjectPath,
        error_callback: ErrorCallback,
    ) {
        // The C++ code logs a warning here, which is left out.
        error_callback(
            UNKNOWN_GATT_MANAGER,
            &format!("{NO_GATT_MANAGER_MESSAGE}{}", application_path.value()),
        );
    }

    /// The object proxy of the adapter at `adapter_object_path`, if there is one.
    fn adapter_object_proxy(&self, adapter_object_path: &ObjectPath) -> Option<Rc<ObjectProxy<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_object_proxy(adapter_object_path)
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothGattManagerClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`. The GATT manager registers no
    /// interface with the object manager.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothGattManagerClient<T> for BluetoothGattManagerClientImpl<T> {
    fn register_application(
        &self,
        adapter_object_path: &ObjectPath,
        application_path: &ObjectPath,
        _options: &Options,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call =
            MethodCall::<T>::new(BLUETOOTH_GATT_MANAGER_INTERFACE, REGISTER_APPLICATION);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(application_path);
            // The parameters of the Options dictionary are undefined, but the
            // method signature still requires a dictionary, so an empty one is
            // passed.
            let mut array_writer = MessageWriter::<T>::new(None);
            writer.open_array("{sv}", &mut array_writer);
            writer.close_container(&mut array_writer);
        }
        let Some(object_proxy) = self.adapter_object_proxy(adapter_object_path) else {
            Self::respond_when_no_proxy_available(adapter_object_path, error_callback);
            return;
        };
        let reply =
            method_reply_callback::<T, Self>(self.self_weak.clone(), callback, error_callback, "");
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn unregister_application(
        &self,
        adapter_object_path: &ObjectPath,
        application_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call =
            MethodCall::<T>::new(BLUETOOTH_GATT_MANAGER_INTERFACE, UNREGISTER_APPLICATION);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(application_path);
        }
        let Some(object_proxy) = self.adapter_object_proxy(adapter_object_path) else {
            Self::respond_when_no_proxy_available(adapter_object_path, error_callback);
            return;
        };
        let reply =
            method_reply_callback::<T, Self>(self.self_weak.clone(), callback, error_callback, "");
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }
}

/// `BluetoothGattManagerClient::Create()`.
pub fn create<T: Transport + 'static>() -> Rc<dyn BluetoothGattManagerClient<T>> {
    BluetoothGattManagerClientImpl::<T>::new()
}
