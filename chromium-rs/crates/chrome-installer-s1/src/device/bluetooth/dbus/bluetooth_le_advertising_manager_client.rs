// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_le_advertising_manager_client.h` and
//! `.cc`.
//!
//! The C++ `base::ObserverList` holds raw pointers. Here observers are held
//! through `Rc`, and the list holds `Weak` pointers, so a dropped observer is
//! skipped.
//!
//! The names in `bluetooth_advertising_manager` and
//! `bluetooth_object_manager` come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. The values here are the BlueZ names. `kErrorFailed` is taken
//! to be `org.bluez.Error.Failed`.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use dbus_s1::message::{ErrorResponse, MessageReader, MessageWriter, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::object_manager::{Interface as ObjectManagerInterface, ObjectManager};
use dbus_s3::property::{Property, PropertyChangedCallback, PropertySet, PropertySetHolder};

use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;

/// `bluetooth_advertising_manager::kBluetoothAdvertisingManagerInterface`.
pub const BLUETOOTH_ADVERTISING_MANAGER_INTERFACE: &str = "org.bluez.LEAdvertisingManager1";
/// `bluetooth_advertising_manager::kRegisterAdvertisement`.
pub const REGISTER_ADVERTISEMENT: &str = "RegisterAdvertisement";
/// `bluetooth_advertising_manager::kUnregisterAdvertisement`.
pub const UNREGISTER_ADVERTISEMENT: &str = "UnregisterAdvertisement";
/// `bluetooth_advertising_manager::kSetAdvertisingIntervals`.
pub const SET_ADVERTISING_INTERVALS: &str = "SetAdvertisingIntervals";
/// `bluetooth_advertising_manager::kResetAdvertising`.
pub const RESET_ADVERTISING: &str = "ResetAdvertising";
/// `bluetooth_advertising_manager::kSupportedFeatures`.
pub const SUPPORTED_FEATURES: &str = "SupportedFeatures";
/// `bluetooth_advertising_manager::kErrorFailed`.
pub const ERROR_FAILED: &str = "org.bluez.Error.Failed";
/// `bluetooth_object_manager::kBluetoothObjectManagerServicePath`.
pub const BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH: &str = "/";
/// `BluetoothLEAdvertisingManagerClient::kNoResponseError`.
pub const NO_RESPONSE_ERROR: &str = "org.chromium.Error.NoResponse";

/// `BluetoothLEAdvertisingManagerClient::ErrorCallback`: receives the error
/// name and the optional error message.
pub type ErrorCallback = Box<dyn FnOnce(&str, &str)>;

/// `BluetoothLEAdvertisingManagerClient::Observer`. Both methods have empty
/// defaults.
pub trait BluetoothLEAdvertisingManagerClientObserver {
    /// `AdvertisingManagerAdded(object_path)`.
    fn advertising_manager_added(&self, _object_path: &ObjectPath) {}

    /// `AdvertisingManagerRemoved(object_path)`.
    fn advertising_manager_removed(&self, _object_path: &ObjectPath) {}
}

/// `BluetoothLEAdvertisingManagerClient::Properties`: the properties of one
/// advertising manager.
pub struct Properties<T: Transport> {
    property_set: Rc<PropertySet<T>>,
    /// `supported_features`. Read-only.
    pub supported_features: Rc<Property<Vec<String>, T>>,
}

impl<T: Transport> Properties<T> {
    /// `Properties(object_proxy, interface_name, callback)`: the property set,
    /// with `supported_features` registered.
    pub fn new(
        object_proxy: Rc<ObjectProxy<T>>,
        interface_name: &str,
        callback: PropertyChangedCallback,
    ) -> Self {
        let property_set = PropertySet::new(object_proxy, interface_name, Some(callback));
        let supported_features = Property::<Vec<String>, T>::new();
        property_set.register_property(SUPPORTED_FEATURES, supported_features.clone());
        Self {
            property_set,
            supported_features,
        }
    }
}

impl<T: Transport + 'static> PropertySetHolder<T> for Properties<T> {
    fn property_set(&self) -> &Rc<PropertySet<T>> {
        &self.property_set
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `BluetoothLEAdvertisingManagerClient`.
pub trait BluetoothLEAdvertisingManagerClient<T: Transport>: BluezDBusClient<T> {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn BluetoothLEAdvertisingManagerClientObserver>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothLEAdvertisingManagerClientObserver>);

    /// `RegisterAdvertisement(manager, advertisement, callback, error_callback)`.
    fn register_advertisement(
        &self,
        manager_object_path: &ObjectPath,
        advertisement_object_path: &ObjectPath,
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
    );

    /// `UnregisterAdvertisement(manager, advertisement, callback,
    /// error_callback)`.
    fn unregister_advertisement(
        &self,
        manager_object_path: &ObjectPath,
        advertisement_object_path: &ObjectPath,
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
    );

    /// `SetAdvertisingInterval(manager, min_interval_ms, max_interval_ms,
    /// callback, error_callback)`.
    fn set_advertising_interval(
        &self,
        manager_object_path: &ObjectPath,
        min_interval_ms: u16,
        max_interval_ms: u16,
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
    );

    /// `ResetAdvertising(manager, callback, error_callback)`.
    fn reset_advertising(
        &self,
        manager_object_path: &ObjectPath,
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
    );

    /// `GetProperties(object_path)`. The C++ returns a `Properties*`. This
    /// returns the holder, which the caller can downcast with `as_any`.
    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>>;
}

/// `BluetoothAdvertisementManagerClientImpl`.
pub struct BluetoothAdvertisementManagerClientImpl<T: Transport> {
    /// The weak pointer to this client, for the object manager and callbacks.
    self_weak: Weak<Self>,
    /// `object_manager_`: set by `init`.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
    /// `observers_`.
    observers: ObserverList<dyn BluetoothLEAdvertisingManagerClientObserver>,
}

impl<T: Transport + 'static> BluetoothAdvertisementManagerClientImpl<T> {
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            object_manager: RefCell::new(None),
            observers: ObserverList::default(),
        })
    }

    /// `CallObjectProxyMethod(manager_object_path, method_call, callback,
    /// error_callback)`. If the adapter does not exist, the error callback
    /// runs at once. In the C++ code this is a `DCHECK`, and the object
    /// manager is then used anyway. Here that case reads as no adapter.
    fn call_object_proxy_method(
        &self,
        manager_object_path: &ObjectPath,
        method_call: &mut MethodCall<T>,
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
    ) {
        let object_manager = self.object_manager.borrow().clone();
        debug_assert!(object_manager.is_some());
        let object_proxy = object_manager
            .and_then(|object_manager| object_manager.get_object_proxy(manager_object_path));
        let Some(object_proxy) = object_proxy else {
            error_callback(ERROR_FAILED, "Adapter does not exist.");
            return;
        };

        // A callback whose client is gone does not run, as with a WeakPtr.
        let weak = self.self_weak.clone();
        object_proxy.call_method_with_error_response(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response, error_response| {
                if weak.upgrade().is_none() {
                    return;
                }
                on_method_response(callback, error_callback, response, error_response);
            }),
        );
    }
}

/// `OnMethodResponse(callback, error_callback, response, error_response)`.
fn on_method_response<T: Transport>(
    callback: Box<dyn FnOnce()>,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    if response.is_some() {
        callback();
        return;
    }
    let (error_name, error_message) = match error_response {
        Some(error_response) => {
            let mut reader = MessageReader::new(Some(&**error_response));
            let error_name = error_response.get_error_name();
            let mut error_message = String::new();
            reader.pop_string(&mut error_message);
            (error_name, error_message)
        }
        None => (NO_RESPONSE_ERROR.to_string(), String::new()),
    };
    error_callback(&error_name, &error_message);
}

impl<T: Transport + 'static> Drop for BluetoothAdvertisementManagerClientImpl<T> {
    /// `~BluetoothAdvertisementManagerClientImpl`: unregisters the interface.
    fn drop(&mut self) {
        if let Some(object_manager) = self.object_manager.get_mut().take() {
            object_manager.unregister_interface(BLUETOOTH_ADVERTISING_MANAGER_INTERFACE);
        }
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothAdvertisementManagerClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(BLUETOOTH_ADVERTISING_MANAGER_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothLEAdvertisingManagerClient<T>
    for BluetoothAdvertisementManagerClientImpl<T>
{
    fn add_observer(&self, observer: &Rc<dyn BluetoothLEAdvertisingManagerClientObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn BluetoothLEAdvertisingManagerClientObserver>) {
        self.observers.remove(observer);
    }

    fn register_advertisement(
        &self,
        manager_object_path: &ObjectPath,
        advertisement_object_path: &ObjectPath,
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = MethodCall::<T>::new(
            BLUETOOTH_ADVERTISING_MANAGER_INTERFACE,
            REGISTER_ADVERTISEMENT,
        );
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(advertisement_object_path);

            // Empty dictionary for options.
            let mut array_writer = MessageWriter::new(None);
            writer.open_array("{sv}", &mut array_writer);
            writer.close_container(&mut array_writer);
        }
        self.call_object_proxy_method(
            manager_object_path,
            &mut method_call,
            callback,
            error_callback,
        );
    }

    fn unregister_advertisement(
        &self,
        manager_object_path: &ObjectPath,
        advertisement_object_path: &ObjectPath,
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = MethodCall::<T>::new(
            BLUETOOTH_ADVERTISING_MANAGER_INTERFACE,
            UNREGISTER_ADVERTISEMENT,
        );
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(advertisement_object_path);
        }
        self.call_object_proxy_method(
            manager_object_path,
            &mut method_call,
            callback,
            error_callback,
        );
    }

    fn set_advertising_interval(
        &self,
        manager_object_path: &ObjectPath,
        min_interval_ms: u16,
        max_interval_ms: u16,
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = MethodCall::<T>::new(
            BLUETOOTH_ADVERTISING_MANAGER_INTERFACE,
            SET_ADVERTISING_INTERVALS,
        );
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_uint16(min_interval_ms);
            writer.append_uint16(max_interval_ms);
        }
        self.call_object_proxy_method(
            manager_object_path,
            &mut method_call,
            callback,
            error_callback,
        );
    }

    fn reset_advertising(
        &self,
        manager_object_path: &ObjectPath,
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
    ) {
        let mut method_call =
            MethodCall::<T>::new(BLUETOOTH_ADVERTISING_MANAGER_INTERFACE, RESET_ADVERTISING);
        self.call_object_proxy_method(
            manager_object_path,
            &mut method_call,
            callback,
            error_callback,
        );
    }

    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_properties(object_path, BLUETOOTH_ADVERTISING_MANAGER_INTERFACE)
    }
}

impl<T: Transport + 'static> ObjectManagerInterface<T>
    for BluetoothAdvertisementManagerClientImpl<T>
{
    /// `CreateProperties(object_proxy, object_path, interface_name)`. The
    /// callback does nothing, as `base::DoNothing()` does.
    fn create_properties(
        &self,
        object_proxy: Rc<ObjectProxy<T>>,
        _object_path: &ObjectPath,
        interface_name: &str,
    ) -> Rc<dyn PropertySetHolder<T>> {
        let callback: PropertyChangedCallback = Rc::new(|_: &str| {});
        Rc::new(Properties::new(object_proxy, interface_name, callback))
    }

    /// `ObjectAdded(object_path, interface_name)`.
    fn object_added(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.advertising_manager_added(object_path));
    }

    /// `ObjectRemoved(object_path, interface_name)`.
    fn object_removed(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.advertising_manager_removed(object_path));
    }
}

/// `BluetoothLEAdvertisingManagerClient::Create()`.
pub fn create<T: Transport + 'static>() -> Rc<dyn BluetoothLEAdvertisingManagerClient<T>> {
    BluetoothAdvertisementManagerClientImpl::<T>::new()
}
