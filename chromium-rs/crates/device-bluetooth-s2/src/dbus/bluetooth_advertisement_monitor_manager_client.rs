// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_advertisement_monitor_manager_client.h`
//! and `.cc`.
//!
//! The constants of `bluetooth_advertisement_monitor_manager::` come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. The values here are the BlueZ names.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use dbus_s1::message::{MessageWriter, MethodCall};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::object_manager::{Interface as ObjectManagerInterface, ObjectManager};
use dbus_s3::property::{Property, PropertyChangedCallback, PropertySet, PropertySetHolder};
use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;

use crate::dbus::{
    method_reply_callback, ErrorCallback, OnceClosure, BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH,
};

/// `bluetooth_advertisement_monitor_manager::kBluetoothAdvertisementMonitorManagerInterface`.
pub const ADVERTISEMENT_MONITOR_MANAGER_INTERFACE: &str = "org.bluez.AdvertisementMonitorManager1";
/// `bluetooth_advertisement_monitor_manager::kSupportedMonitorTypes`.
pub const SUPPORTED_MONITOR_TYPES: &str = "SupportedMonitorTypes";
/// `bluetooth_advertisement_monitor_manager::kSupportedFeatures`.
pub const SUPPORTED_FEATURES: &str = "SupportedFeatures";
/// `bluetooth_advertisement_monitor_manager::kRegisterMonitor`.
pub const REGISTER_MONITOR: &str = "RegisterMonitor";
/// `bluetooth_advertisement_monitor_manager::kUnregisterMonitor`.
pub const UNREGISTER_MONITOR: &str = "UnregisterMonitor";

/// `org.chromium.Error.Failed`: `kFailedError`.
const FAILED_ERROR: &str = "org.chromium.Error.Failed";
/// The message of the reply when there is neither a reply nor an error.
const NO_RESPONSE_MESSAGE: &str = "D-Bus did not provide a response.";

/// `BluetoothAdvertisementMonitorManagerClient::Properties`: the properties of
/// the advertisement monitor manager, both read-only.
pub struct Properties<T: Transport> {
    property_set: Rc<PropertySet<T>>,
    /// `supported_monitor_types`: the types of advertisement monitors.
    pub supported_monitor_types: Rc<Property<Vec<String>, T>>,
    /// `supported_features`: the features of advertisement monitoring.
    pub supported_features: Rc<Property<Vec<String>, T>>,
}

impl<T: Transport> Properties<T> {
    /// `Properties(object_proxy, interface_name, callback)`, with both
    /// properties registered.
    pub fn new(
        object_proxy: Rc<ObjectProxy<T>>,
        interface_name: &str,
        callback: PropertyChangedCallback,
    ) -> Self {
        let property_set = PropertySet::new(object_proxy, interface_name, Some(callback));
        let supported_monitor_types = Property::<Vec<String>, T>::new();
        property_set.register_property(SUPPORTED_MONITOR_TYPES, supported_monitor_types.clone());
        let supported_features = Property::<Vec<String>, T>::new();
        property_set.register_property(SUPPORTED_FEATURES, supported_features.clone());
        Self {
            property_set,
            supported_monitor_types,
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

/// `BluetoothAdvertisementMonitorManagerClient::Observer`.
pub trait BluetoothAdvertisementMonitorManagerClientObserver {
    /// `SupportedAdvertisementMonitorFeaturesChanged()`. Pure virtual in C++.
    fn supported_advertisement_monitor_features_changed(&self);
}

/// `BluetoothAdvertisementMonitorManagerClient`.
pub trait BluetoothAdvertisementMonitorManagerClient<T: Transport>: BluezDBusClient<T> {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn BluetoothAdvertisementMonitorManagerClientObserver>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(
        &self,
        observer: &Rc<dyn BluetoothAdvertisementMonitorManagerClientObserver>,
    );

    /// `RegisterMonitor(application, adapter, callback, error_callback)`.
    fn register_monitor(
        &self,
        application: &ObjectPath,
        adapter: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `UnregisterMonitor(application, adapter, callback, error_callback)`.
    fn unregister_monitor(
        &self,
        application: &ObjectPath,
        adapter: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `GetProperties(object_path)`. The C++ returns a `Properties*`. This
    /// returns the holder, which the caller can downcast with `as_any`.
    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>>;
}

/// `BluetoothAdvertisementMonitorManagerClientImpl`.
pub struct BluetoothAdvertisementMonitorManagerClientImpl<T: Transport> {
    /// The weak pointer to this client, for the object manager and callbacks.
    self_weak: Weak<Self>,
    /// `object_manager_`: set by `init`.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
    /// `observers_`.
    observers: ObserverList<dyn BluetoothAdvertisementMonitorManagerClientObserver>,
}

impl<T: Transport + 'static> BluetoothAdvertisementMonitorManagerClientImpl<T> {
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            object_manager: RefCell::new(None),
            observers: ObserverList::default(),
        })
    }

    /// `OnPropertyChanged(object_path, property_name)`: only a change of
    /// `SupportedFeatures` informs the observers.
    fn on_property_changed(&self, _object_path: &ObjectPath, property_name: &str) {
        if property_name == SUPPORTED_FEATURES {
            self.observers.notify(|observer| {
                observer.supported_advertisement_monitor_features_changed();
            });
        }
    }

    /// `CallObjectProxyMethod(manager_object_path, method_call, callback,
    /// error_callback)`: calls the method of the manager at
    /// `manager_object_path`.
    fn call_object_proxy_method(
        &self,
        manager_object_path: &ObjectPath,
        method_call: &mut MethodCall<T>,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let object_proxy = self
            .object_manager
            .borrow()
            .as_ref()
            .and_then(|object_manager| object_manager.get_object_proxy(manager_object_path));
        let Some(object_proxy) = object_proxy else {
            error_callback(FAILED_ERROR, "Adapter does not exist.");
            return;
        };
        let reply = method_reply_callback::<T, Self>(
            self.self_weak.clone(),
            callback,
            error_callback,
            NO_RESPONSE_MESSAGE,
        );
        object_proxy.call_method_with_error_response(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }
}

impl<T: Transport> Drop for BluetoothAdvertisementMonitorManagerClientImpl<T> {
    /// `~BluetoothAdvertisementMonitorManagerClientImpl`: unregisters the
    /// advertisement monitor manager interface.
    fn drop(&mut self) {
        // There is an instance of this client that is created but not
        // initialized on Linux. See 'Alternate D-Bus Client' note in
        // bluez_dbus_manager.h.
        if let Some(object_manager) = self.object_manager.get_mut().take() {
            object_manager.unregister_interface(ADVERTISEMENT_MONITOR_MANAGER_INTERFACE);
        }
    }
}

impl<T: Transport + 'static> BluezDBusClient<T>
    for BluetoothAdvertisementMonitorManagerClientImpl<T>
{
    /// `Init(bus, bluetooth_service_name)`.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(ADVERTISEMENT_MONITOR_MANAGER_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothAdvertisementMonitorManagerClient<T>
    for BluetoothAdvertisementMonitorManagerClientImpl<T>
{
    fn add_observer(&self, observer: &Rc<dyn BluetoothAdvertisementMonitorManagerClientObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(
        &self,
        observer: &Rc<dyn BluetoothAdvertisementMonitorManagerClientObserver>,
    ) {
        self.observers.remove(observer);
    }

    fn register_monitor(
        &self,
        application: &ObjectPath,
        adapter: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call =
            MethodCall::<T>::new(ADVERTISEMENT_MONITOR_MANAGER_INTERFACE, REGISTER_MONITOR);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(application);
        }
        self.call_object_proxy_method(adapter, &mut method_call, callback, error_callback);
    }

    fn unregister_monitor(
        &self,
        application: &ObjectPath,
        adapter: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call =
            MethodCall::<T>::new(ADVERTISEMENT_MONITOR_MANAGER_INTERFACE, UNREGISTER_MONITOR);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(application);
        }
        self.call_object_proxy_method(adapter, &mut method_call, callback, error_callback);
    }

    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_properties(object_path, ADVERTISEMENT_MONITOR_MANAGER_INTERFACE)
    }
}

impl<T: Transport + 'static> ObjectManagerInterface<T>
    for BluetoothAdvertisementMonitorManagerClientImpl<T>
{
    /// `CreateProperties(object_proxy, object_path, interface_name)`.
    fn create_properties(
        &self,
        object_proxy: Rc<ObjectProxy<T>>,
        object_path: &ObjectPath,
        interface_name: &str,
    ) -> Rc<dyn PropertySetHolder<T>> {
        let weak = self.self_weak.clone();
        let object_path = object_path.clone();
        let callback: PropertyChangedCallback = Rc::new(move |property_name: &str| {
            if let Some(client) = weak.upgrade() {
                client.on_property_changed(&object_path, property_name);
            }
        });
        Rc::new(Properties::new(object_proxy, interface_name, callback))
    }
}

/// `BluetoothAdvertisementMonitorManagerClient::Create()`.
pub fn create<T: Transport + 'static>() -> Rc<dyn BluetoothAdvertisementMonitorManagerClient<T>> {
    BluetoothAdvertisementMonitorManagerClientImpl::<T>::new()
}
