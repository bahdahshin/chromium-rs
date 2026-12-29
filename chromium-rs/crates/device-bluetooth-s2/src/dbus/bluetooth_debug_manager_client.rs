// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_debug_manager_client.h` and `.cc`.
//!
//! The constants of `bluetooth_debug::` come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. The values here are the names the C++ code uses.
//!
//! The lower bounds of the log levels are 0, and `uint8_t` cannot be below 0,
//! so the C++ checks against them are left out. The C++ `object_proxy_` and
//! `object_manager_` are null until `Init` runs. Calling a method before that
//! gives the error reply `org.chromium.Error.NoResponse` here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use dbus_s1::message::{MessageWriter, MethodCall};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::object_manager::{Interface as ObjectManagerInterface, ObjectManager};
use dbus_s3::property::PropertySetHolder;
use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;

use crate::dbus::{
    method_reply_callback, ErrorCallback, OnceClosure, PlainPropertySet,
    BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH,
};

/// `BluetoothDebugManagerClient::kNoResponseError`.
pub use crate::dbus::NO_RESPONSE_ERROR;

/// `kBluetoothDebugObjectPath`.
pub const BLUETOOTH_DEBUG_OBJECT_PATH: &str = "/org/chromium/Bluetooth";
/// `bluetooth_debug::kBluetoothDebugInterface`.
pub const BLUETOOTH_DEBUG_INTERFACE: &str = "org.chromium.BluetoothDebug";
/// `kLLPrivacy`: the name of the method that enables or disables LL privacy.
pub const SET_LL_PRIVACY: &str = "SetLLPrivacy";
/// `bluetooth_debug::kSetBluetoothQualityReport`.
pub const SET_BLUETOOTH_QUALITY_REPORT: &str = "SetBluetoothQualityReport";
/// `bluetooth_debug::kSetLevels`.
pub const SET_LEVELS: &str = "SetLevels";

/// `kMinBluezLevel`. The lower bound is not checked, as `u8` is never below it.
pub const MIN_BLUEZ_LEVEL: u8 = 0;
/// `kMinKernelLevel`. The lower bound is not checked, as `u8` is never below it.
pub const MIN_KERNEL_LEVEL: u8 = 0;
/// `kMaxBluezLevel`.
pub const MAX_BLUEZ_LEVEL: u8 = 2;
/// `kMaxKernelLevel`.
pub const MAX_KERNEL_LEVEL: u8 = 1;

/// `BluetoothDebugManagerClient::kInvalidArgumentError`.
pub const INVALID_ARGUMENT_ERROR: &str = "org.chromium.Error.InvalidArgument";

/// `BluetoothDebugManagerClient`.
pub trait BluetoothDebugManagerClient<T: Transport>: BluezDBusClient<T> {
    /// `SetLLPrivacy(enable, callback, error_callback)`: enables or disables
    /// LL privacy.
    fn set_ll_privacy(&self, enable: bool, callback: OnceClosure, error_callback: ErrorCallback);

    /// `SetBluetoothQualityReport(enable, callback, error_callback)`: enables
    /// or disables the Bluetooth Quality Report.
    fn set_bluetooth_quality_report(
        &self,
        enable: bool,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `SetLogLevels(bluez_level, kernel_level, callback, error_callback)`:
    /// sets the levels of logging verbosity of the Bluetooth daemons and of the
    /// kernel. A level above its maximum is an invalid argument.
    fn set_log_levels(
        &self,
        bluez_level: u8,
        kernel_level: u8,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );
}

/// `BluetoothDebugManagerClientImpl`.
pub struct BluetoothDebugManagerClientImpl<T: Transport> {
    /// The weak pointer to this client, for the object manager and callbacks.
    self_weak: Weak<Self>,
    /// `object_proxy_`: set by `init`.
    object_proxy: RefCell<Option<Rc<ObjectProxy<T>>>>,
    /// `object_manager_`: set by `init`.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
}

impl<T: Transport + 'static> BluetoothDebugManagerClientImpl<T> {
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            object_proxy: RefCell::new(None),
            object_manager: RefCell::new(None),
        })
    }

    /// Calls `method_call` on the debug manager, and runs the callbacks with its
    /// reply. Without an object proxy, the call is not sent, and the error
    /// callback gets `org.chromium.Error.NoResponse`.
    fn call_method(
        &self,
        method_call: &mut MethodCall<T>,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let Some(object_proxy) = self.object_proxy.borrow().clone() else {
            error_callback(NO_RESPONSE_ERROR, "");
            return;
        };
        let reply =
            method_reply_callback::<T, Self>(self.self_weak.clone(), callback, error_callback, "");
        object_proxy.call_method_with_error_response(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothDebugManagerClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        *self.object_proxy.borrow_mut() = Some(bus.get_object_proxy(
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_DEBUG_OBJECT_PATH),
        ));
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(BLUETOOTH_DEBUG_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothDebugManagerClient<T> for BluetoothDebugManagerClientImpl<T> {
    fn set_ll_privacy(&self, enable: bool, callback: OnceClosure, error_callback: ErrorCallback) {
        let mut method_call = MethodCall::<T>::new(BLUETOOTH_DEBUG_INTERFACE, SET_LL_PRIVACY);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_bool(enable);
        }
        self.call_method(&mut method_call, callback, error_callback);
    }

    fn set_bluetooth_quality_report(
        &self,
        enable: bool,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call =
            MethodCall::<T>::new(BLUETOOTH_DEBUG_INTERFACE, SET_BLUETOOTH_QUALITY_REPORT);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            // The D-Bus method takes a byte, so `enable` is sent as 0 or 1.
            writer.append_byte(u8::from(enable));
        }
        self.call_method(&mut method_call, callback, error_callback);
    }

    fn set_log_levels(
        &self,
        bluez_level: u8,
        kernel_level: u8,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        if bluez_level > MAX_BLUEZ_LEVEL {
            error_callback(INVALID_ARGUMENT_ERROR, "bluez_level is out of range.");
            return;
        }
        if kernel_level > MAX_KERNEL_LEVEL {
            error_callback(INVALID_ARGUMENT_ERROR, "kernel_level is out of range.");
            return;
        }
        let mut method_call = MethodCall::<T>::new(BLUETOOTH_DEBUG_INTERFACE, SET_LEVELS);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_byte(bluez_level);
            writer.append_byte(kernel_level);
        }
        self.call_method(&mut method_call, callback, error_callback);
    }
}

impl<T: Transport + 'static> ObjectManagerInterface<T> for BluetoothDebugManagerClientImpl<T> {
    /// `CreateProperties(object_proxy, object_path, interface_name)`: the debug
    /// manager has no properties.
    fn create_properties(
        &self,
        object_proxy: Rc<ObjectProxy<T>>,
        _object_path: &ObjectPath,
        interface_name: &str,
    ) -> Rc<dyn PropertySetHolder<T>> {
        Rc::new(PlainPropertySet::new(object_proxy, interface_name))
    }
}

/// `BluetoothDebugManagerClient::Create()`.
pub fn create<T: Transport + 'static>() -> Rc<dyn BluetoothDebugManagerClient<T>> {
    BluetoothDebugManagerClientImpl::<T>::new()
}
