// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_input_client.h` and `.cc`.
//!
//! The C++ `base::ObserverList` holds raw pointers. Here observers are held
//! through `Rc`, and the list holds `Weak` pointers, so a dropped observer is
//! skipped.
//!
//! The constants `bluetooth_input::kBluetoothInputInterface`,
//! `bluetooth_input::kReconnectModeProperty` and
//! `bluetooth_object_manager::kBluetoothObjectManagerServicePath` come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. The values here are the names that BlueZ uses for the same
//! interface and property. The C++ values could not be compared with them, so
//! they are not checked against that header.

use std::any::Any;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::object_manager::{Interface as ObjectManagerInterface, ObjectManager};
use dbus_s3::property::{Property, PropertyChangedCallback, PropertySet, PropertySetHolder};

use crate::dbus::bluez_dbus_client::BluezDBusClient;

/// `bluetooth_input::kBluetoothInputInterface`.
pub const BLUETOOTH_INPUT_INTERFACE: &str = "org.bluez.Input1";
/// `bluetooth_input::kReconnectModeProperty`.
pub const RECONNECT_MODE_PROPERTY: &str = "ReconnectMode";
/// `bluetooth_object_manager::kBluetoothObjectManagerServicePath`.
pub const BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH: &str = "/";

/// `BluetoothInputClient::Properties`: the properties of one input device.
pub struct Properties<T: Transport> {
    property_set: Rc<PropertySet<T>>,
    /// `reconnect_mode`.
    pub reconnect_mode: Rc<Property<String, T>>,
}

impl<T: Transport> Properties<T> {
    /// `Properties(object_proxy, interface_name, callback)`: the property set,
    /// with `reconnect_mode` registered.
    pub fn new(
        object_proxy: Rc<ObjectProxy<T>>,
        interface_name: &str,
        callback: PropertyChangedCallback,
    ) -> Self {
        let property_set = PropertySet::new(object_proxy, interface_name, Some(callback));
        let reconnect_mode = Property::<String, T>::new();
        property_set.register_property(RECONNECT_MODE_PROPERTY, reconnect_mode.clone());
        Self {
            property_set,
            reconnect_mode,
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

/// `BluetoothInputClient::Observer`. All methods have empty defaults.
pub trait BluetoothInputClientObserver {
    /// `InputAdded(object_path)`.
    fn input_added(&self, _object_path: &ObjectPath) {}

    /// `InputRemoved(object_path)`.
    fn input_removed(&self, _object_path: &ObjectPath) {}

    /// `InputPropertyChanged(object_path, property_name)`.
    fn input_property_changed(&self, _object_path: &ObjectPath, _property_name: &str) {}
}

/// `BluetoothInputClient`.
pub trait BluetoothInputClient<T: Transport>: BluezDBusClient<T> {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn BluetoothInputClientObserver>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothInputClientObserver>);

    /// `GetProperties(object_path)`. The C++ returns a `Properties*`. This returns
    /// the holder, which the caller can downcast with `as_any`.
    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>>;
}

/// `BluetoothInputClientImpl`.
pub struct BluetoothInputClientImpl<T: Transport> {
    /// The weak pointer to this client, for the object manager and callbacks.
    self_weak: Weak<Self>,
    /// `object_manager_`: set by `init`.
    object_manager: std::cell::RefCell<Option<Rc<ObjectManager<T>>>>,
    /// `observers_`.
    observers: ObserverList<dyn BluetoothInputClientObserver>,
}

impl<T: Transport + 'static> BluetoothInputClientImpl<T> {
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            object_manager: std::cell::RefCell::new(None),
            observers: ObserverList::default(),
        })
    }

    /// `OnPropertyChanged(object_path, property_name)`.
    fn on_property_changed(&self, object_path: &ObjectPath, property_name: &str) {
        self.observers.notify(|observer| {
            observer.input_property_changed(object_path, property_name);
        });
    }
}

impl<T: Transport + 'static> Drop for BluetoothInputClientImpl<T> {
    /// `~BluetoothInputClientImpl`: unregisters the interface.
    fn drop(&mut self) {
        if let Some(object_manager) = self.object_manager.get_mut().take() {
            object_manager.unregister_interface(BLUETOOTH_INPUT_INTERFACE);
        }
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothInputClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`: gets the object manager of the
    /// service and registers this client for the input interface.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(BLUETOOTH_INPUT_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothInputClient<T> for BluetoothInputClientImpl<T> {
    fn add_observer(&self, observer: &Rc<dyn BluetoothInputClientObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn BluetoothInputClientObserver>) {
        self.observers.remove(observer);
    }

    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_properties(object_path, BLUETOOTH_INPUT_INTERFACE)
    }
}

impl<T: Transport + 'static> ObjectManagerInterface<T> for BluetoothInputClientImpl<T> {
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
            .notify(|observer| observer.input_added(object_path));
    }

    /// `ObjectRemoved(object_path, interface_name)`.
    fn object_removed(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.input_removed(object_path));
    }
}

/// `BluetoothInputClient::Create()`.
pub fn create<T: Transport + 'static>() -> Rc<dyn BluetoothInputClient<T>> {
    BluetoothInputClientImpl::<T>::new()
}
