// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_battery_client.h` and `.cc`.
//!
//! The constants of `bluetooth_battery::` come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. The values here are the BlueZ names.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::object_manager::{Interface as ObjectManagerInterface, ObjectManager};
use dbus_s3::property::{Property, PropertyChangedCallback, PropertySet, PropertySetHolder};
use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;

use crate::dbus::{BLUETOOTH_ADAPTER_INTERFACE, BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH};

/// `bluetooth_battery::kBluetoothBatteryInterface`.
pub const BLUETOOTH_BATTERY_INTERFACE: &str = "org.bluez.Battery1";
/// `bluetooth_battery::kPercentageProperty`.
pub const PERCENTAGE_PROPERTY: &str = "Percentage";

/// `BluetoothBatteryClient::Properties`: the properties of `org.bluez.Battery1`.
pub struct Properties<T: Transport> {
    property_set: Rc<PropertySet<T>>,
    /// `percentage`: the percentage (0-100) of the battery, read-only.
    pub percentage: Rc<Property<u8, T>>,
}

impl<T: Transport> Properties<T> {
    /// `Properties(object_proxy, interface_name, callback)`, with `percentage`
    /// registered.
    pub fn new(
        object_proxy: Rc<ObjectProxy<T>>,
        interface_name: &str,
        callback: PropertyChangedCallback,
    ) -> Self {
        let property_set = PropertySet::new(object_proxy, interface_name, Some(callback));
        let percentage = Property::<u8, T>::new();
        property_set.register_property(PERCENTAGE_PROPERTY, percentage.clone());
        Self {
            property_set,
            percentage,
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

/// `BluetoothBatteryClient::Observer`. All methods have empty defaults.
pub trait BluetoothBatteryClientObserver {
    /// `BatteryAdded(object_path)`: the remote battery is added to the set of
    /// known batteries.
    fn battery_added(&self, _object_path: &ObjectPath) {}

    /// `BatteryRemoved(object_path)`: the remote battery is removed from the
    /// set of known batteries.
    fn battery_removed(&self, _object_path: &ObjectPath) {}

    /// `BatteryPropertyChanged(object_path, property_name)`.
    fn battery_property_changed(&self, _object_path: &ObjectPath, _property_name: &str) {}
}

/// `BluetoothBatteryClient`.
pub trait BluetoothBatteryClient<T: Transport>: BluezDBusClient<T> {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn BluetoothBatteryClientObserver>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothBatteryClientObserver>);

    /// `GetProperties(object_path)`. The C++ returns a `Properties*`. This
    /// returns the holder, which the caller can downcast with `as_any`.
    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>>;
}

/// `BluetoothBatteryClientImpl`.
pub struct BluetoothBatteryClientImpl<T: Transport> {
    /// The weak pointer to this client, for the object manager and callbacks.
    self_weak: Weak<Self>,
    /// `object_manager_`: set by `init`.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
    /// `observers_`.
    observers: ObserverList<dyn BluetoothBatteryClientObserver>,
}

impl<T: Transport + 'static> BluetoothBatteryClientImpl<T> {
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
            observer.battery_property_changed(object_path, property_name);
        });
    }
}

impl<T: Transport> Drop for BluetoothBatteryClientImpl<T> {
    /// `~BluetoothBatteryClientImpl`. The C++ code unregisters
    /// `bluetooth_adapter::kBluetoothAdapterInterface` here, not the battery
    /// interface. The port does the same, on its own object manager.
    fn drop(&mut self) {
        // There is an instance of this client that is created but not
        // initialized on Linux. See 'Alternate D-Bus Client' note in
        // bluez_dbus_manager.h.
        if let Some(object_manager) = self.object_manager.get_mut().take() {
            object_manager.unregister_interface(BLUETOOTH_ADAPTER_INTERFACE);
        }
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothBatteryClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(BLUETOOTH_BATTERY_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothBatteryClient<T> for BluetoothBatteryClientImpl<T> {
    fn add_observer(&self, observer: &Rc<dyn BluetoothBatteryClientObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn BluetoothBatteryClientObserver>) {
        self.observers.remove(observer);
    }

    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_properties(object_path, BLUETOOTH_BATTERY_INTERFACE)
    }
}

impl<T: Transport + 'static> ObjectManagerInterface<T> for BluetoothBatteryClientImpl<T> {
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
            .notify(|observer| observer.battery_added(object_path));
    }

    /// `ObjectRemoved(object_path, interface_name)`.
    fn object_removed(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.battery_removed(object_path));
    }
}

/// `BluetoothBatteryClient::Create()`.
pub fn create<T: Transport + 'static>() -> Rc<dyn BluetoothBatteryClient<T>> {
    BluetoothBatteryClientImpl::<T>::new()
}
