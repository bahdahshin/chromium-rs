// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_admin_policy_client.h` and `.cc`.
//!
//! The constants of `bluetooth_admin_policy::` come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. The values here are the BlueZ and Chromium names as the C++
//! code uses them.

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
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;

use crate::dbus::{
    method_reply_callback, ErrorCallback, OnceClosure, BLUETOOTH_ADAPTER_INTERFACE,
    BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH,
};

/// `bluetooth_admin_policy::kBluetoothAdminPolicyStatusInterface`.
pub const ADMIN_POLICY_STATUS_INTERFACE: &str = "org.bluez.AdminPolicyStatus1";
/// `bluetooth_admin_policy::kBluetoothAdminPolicySetInterface`.
pub const ADMIN_POLICY_SET_INTERFACE: &str = "org.bluez.AdminPolicySet1";
/// `bluetooth_admin_policy::kServiceAllowListProperty`.
pub const SERVICE_ALLOW_LIST_PROPERTY: &str = "ServiceAllowList";
/// `bluetooth_admin_policy::kIsBlockedByPolicyProperty`.
pub const IS_BLOCKED_BY_POLICY_PROPERTY: &str = "IsBlockedByPolicy";
/// `bluetooth_admin_policy::kSetServiceAllowList`.
pub const SET_SERVICE_ALLOW_LIST: &str = "SetServiceAllowList";

/// `org.chromium.Error.UnknownAdminPolicy`: `kUnknownAdminPolicyError`.
const UNKNOWN_ADMIN_POLICY_ERROR: &str = "org.chromium.Error.UnknownAdminPolicy";

/// `BluetoothAdminPolicyClient::UUIDList`.
pub type UuidList = Vec<BluetoothUuid>;

/// `BluetoothAdminPolicyClient::Properties`: the properties of
/// `org.bluez.AdminPolicyStatus1`.
pub struct Properties<T: Transport> {
    property_set: Rc<PropertySet<T>>,
    /// `service_allow_list`: read-only.
    pub service_allow_list: Rc<Property<Vec<String>, T>>,
    /// `is_blocked_by_policy`: read-only.
    pub is_blocked_by_policy: Rc<Property<bool, T>>,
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
        let service_allow_list = Property::<Vec<String>, T>::new();
        property_set.register_property(SERVICE_ALLOW_LIST_PROPERTY, service_allow_list.clone());
        let is_blocked_by_policy = Property::<bool, T>::new();
        property_set.register_property(IS_BLOCKED_BY_POLICY_PROPERTY, is_blocked_by_policy.clone());
        Self {
            property_set,
            service_allow_list,
            is_blocked_by_policy,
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

/// `BluetoothAdminPolicyClient::Observer`. All methods are required, as the
/// C++ ones are pure virtual.
pub trait BluetoothAdminPolicyClientObserver {
    /// `AdminPolicyAdded(object_path)`.
    fn admin_policy_added(&self, object_path: &ObjectPath);

    /// `AdminPolicyRemoved(object_path)`.
    fn admin_policy_removed(&self, object_path: &ObjectPath);

    /// `AdminPolicyPropertyChanged(object_path, property_name)`.
    fn admin_policy_property_changed(&self, object_path: &ObjectPath, property_name: &str);
}

/// `BluetoothAdminPolicyClient`.
pub trait BluetoothAdminPolicyClient<T: Transport>: BluezDBusClient<T> {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn BluetoothAdminPolicyClientObserver>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothAdminPolicyClientObserver>);

    /// `GetProperties(object_path)`. The C++ returns a `Properties*`. This
    /// returns the holder, which the caller can downcast with `as_any`.
    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>>;

    /// `SetServiceAllowList(object_path, service_uuids, callback, error_callback)`.
    fn set_service_allow_list(
        &self,
        object_path: &ObjectPath,
        service_uuids: &UuidList,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );
}

/// `BluetoothAdminPolicyClientImpl`.
pub struct BluetoothAdminPolicyClientImpl<T: Transport> {
    /// The weak pointer to this client, for the object manager and callbacks.
    self_weak: Weak<Self>,
    /// `object_manager_`: set by `init`.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
    /// `observers_`.
    observers: ObserverList<dyn BluetoothAdminPolicyClientObserver>,
}

impl<T: Transport + 'static> BluetoothAdminPolicyClientImpl<T> {
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            object_manager: RefCell::new(None),
            observers: ObserverList::default(),
        })
    }

    /// `OnPropertyChanged(object_path, property_name)`.
    fn on_property_changed(&self, object_path: &ObjectPath, property_name: &str) {
        self.observers.notify(|observer| {
            observer.admin_policy_property_changed(object_path, property_name);
        });
    }
}

impl<T: Transport> Drop for BluetoothAdminPolicyClientImpl<T> {
    /// `~BluetoothAdminPolicyClientImpl`. The C++ code unregisters
    /// `bluetooth_adapter::kBluetoothAdapterInterface` here, not the admin
    /// policy interface. The port does the same, on its own object manager.
    fn drop(&mut self) {
        // There is an instance of this client that is created but not
        // initialized on Linux. See 'Alternate D-Bus Client' note in
        // bluez_dbus_manager.h.
        if let Some(object_manager) = self.object_manager.get_mut().take() {
            object_manager.unregister_interface(BLUETOOTH_ADAPTER_INTERFACE);
        }
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothAdminPolicyClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(ADMIN_POLICY_STATUS_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothAdminPolicyClient<T> for BluetoothAdminPolicyClientImpl<T> {
    fn add_observer(&self, observer: &Rc<dyn BluetoothAdminPolicyClientObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn BluetoothAdminPolicyClientObserver>) {
        self.observers.remove(observer);
    }

    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_properties(object_path, ADMIN_POLICY_STATUS_INTERFACE)
    }

    fn set_service_allow_list(
        &self,
        object_path: &ObjectPath,
        service_uuids: &UuidList,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let uuid_array: Vec<String> = service_uuids
            .iter()
            .map(|uuid| uuid.canonical_value().to_string())
            .collect();
        let mut method_call =
            MethodCall::<T>::new(ADMIN_POLICY_SET_INTERFACE, SET_SERVICE_ALLOW_LIST);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_array_of_strings(&uuid_array);
        }
        let object_proxy = self
            .object_manager
            .borrow()
            .as_ref()
            .and_then(|object_manager| object_manager.get_object_proxy(object_path));
        let Some(object_proxy) = object_proxy else {
            error_callback(UNKNOWN_ADMIN_POLICY_ERROR, "");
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

impl<T: Transport + 'static> ObjectManagerInterface<T> for BluetoothAdminPolicyClientImpl<T> {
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

    /// `ObjectAdded(object_path, interface_name)`.
    fn object_added(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.admin_policy_added(object_path));
    }

    /// `ObjectRemoved(object_path, interface_name)`.
    fn object_removed(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.admin_policy_removed(object_path));
    }
}

/// `BluetoothAdminPolicyClient::Create()`.
pub fn create<T: Transport + 'static>() -> Rc<dyn BluetoothAdminPolicyClient<T>> {
    BluetoothAdminPolicyClientImpl::<T>::new()
}
