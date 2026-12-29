// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_battery_manager_client.h` and `.cc`:
//! the client of the Floss battery manager. It registers a callback for the
//! battery information of remote devices, and asks for that information.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use components_update_client_s1::version::Version;
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{MessageReader, MessageWriter};
use dbus_s1::object_path::ObjectPath;
use device_bluetooth_s3::exported_callback_manager::ExportedCallbackManager;
use device_bluetooth_s3::floss_dbus_client::{
    battery_manager, DBusRead, DBusResult, DBusType, DBusTypeInfo, DBusWrite, FlossDBusClient,
    FlossDeviceId, ResponseCallback, BATTERY_MANAGER_INTERFACE,
};

use crate::floss_client::{call_method, FlossClientBus};

/// `floss::kExportedCallbacksPath` of the battery manager.
pub const EXPORTED_CALLBACKS_PATH: &str = "/org/chromium/bluetooth/battery_manager/callback";

/// `floss::Battery`: one battery of a remote device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Battery {
    /// `percentage`.
    pub percentage: u32,
    /// `variant`.
    pub variant: String,
}

/// `floss::BatterySet`: the batteries of one remote device, with their source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatterySet {
    /// `address`.
    pub address: String,
    /// `source_uuid`.
    pub source_uuid: String,
    /// `source_info`.
    pub source_info: String,
    /// `batteries`.
    pub batteries: Vec<Battery>,
}

/// `floss::FlossBatteryManagerClientObserver`. The default methods do nothing.
pub trait FlossBatteryManagerClientObserver {
    /// `BatteryInfoUpdated`: the batteries of `remote_address` changed.
    fn battery_info_updated(&self, remote_address: String, battery_set: BatterySet) {
        let _ = (remote_address, battery_set);
    }
}

/// `floss::FlossBatteryManagerClient`.
///
/// The client is an `Rc`, because its exported callback holds a `Weak` pointer
/// to it. Observers are held weakly, as in `base::ObserverList`.
pub struct FlossBatteryManagerClient<L: LibDbus + 'static> {
    /// The weak pointer to this client, for the bound callbacks and for export.
    self_weak: Weak<Self>,
    /// `version_`.
    version: RefCell<Version>,
    /// `bus_`: the bus, set by [`Self::init`].
    bus: RefCell<Option<Rc<dyn FlossClientBus<L>>>>,
    /// `battery_manager_adapter_path_`.
    battery_manager_adapter_path: RefCell<ObjectPath>,
    /// `service_name_`.
    service_name: RefCell<String>,
    /// `observers_`.
    observers: ObserverList<dyn FlossBatteryManagerClientObserver>,
    /// `exported_callback_manager_`: the callbacks of the battery manager, which
    /// are this client.
    exported_callback_manager:
        RefCell<ExportedCallbackManager<L, dyn FlossBatteryManagerClientObserver>>,
    /// `battery_manager_callback_id_`: the id of the registered callback.
    battery_manager_callback_id: Cell<Option<u32>>,
    /// `on_ready_`: runs once the callback is registered.
    on_ready: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl<L: LibDbus + 'static> FlossBatteryManagerClient<L> {
    /// `FlossBatteryManagerClient::Create()`.
    pub fn create() -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            version: RefCell::new(Version::default()),
            bus: RefCell::new(None),
            battery_manager_adapter_path: RefCell::new(ObjectPath::new("")),
            service_name: RefCell::new(String::new()),
            observers: ObserverList::default(),
            exported_callback_manager: RefCell::new(ExportedCallbackManager::new(
                battery_manager::CALLBACK_INTERFACE,
            )),
            battery_manager_callback_id: Cell::new(None),
            on_ready: RefCell::new(None),
        })
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn FlossBatteryManagerClientObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn FlossBatteryManagerClientObserver>) {
        self.observers.remove(observer);
    }

    /// `GetBatteryInformation`: the batteries of `device`, or none if the
    /// manager has no information about it.
    pub fn get_battery_information(
        &self,
        callback: ResponseCallback<Option<BatterySet>>,
        device: &FlossDeviceId,
    ) {
        self.call_battery_manager_method(
            callback,
            battery_manager::GET_BATTERY_INFORMATION,
            (device.address.clone(),),
        );
    }

    /// `Init`: exports the callbacks and registers them with the battery
    /// manager. `on_ready` runs once the registration succeeded.
    pub fn init(
        self: &Rc<Self>,
        bus: Rc<dyn FlossClientBus<L>>,
        service_name: &str,
        adapter_index: i32,
        version: Version,
        on_ready: Box<dyn FnOnce()>,
    ) {
        *self.bus.borrow_mut() = Some(Rc::clone(&bus));
        *self.service_name.borrow_mut() = service_name.to_string();
        let adapter_path = FlossDBusClient::generate_battery_manager_path(adapter_index);
        *self.battery_manager_adapter_path.borrow_mut() = ObjectPath::new(adapter_path.value());
        *self.version.borrow_mut() = version;

        if !bus.has_object_proxy(service_name, &adapter_path) {
            // LOG(ERROR): the object proxy was null.
            return;
        }

        let mut manager = self.exported_callback_manager.borrow_mut();
        manager.init(Rc::clone(&bus)
            as Rc<
                dyn device_bluetooth_s3::exported_callback_manager::ExportCallbackBus<L>,
            >);
        manager.add_method(
            battery_manager::ON_BATTERY_INFO_UPDATED,
            |observer: &(dyn FlossBatteryManagerClientObserver + 'static),
             (address, set): (String, BatterySet)| {
                observer.battery_info_updated(address, set);
            },
        );
        let weak: Weak<dyn FlossBatteryManagerClientObserver> = self.self_weak.clone();
        let weak_self = self.self_weak.clone();
        let exported = manager.export_callback(
            &ObjectPath::new(EXPORTED_CALLBACKS_PATH),
            weak,
            Box::new(move || {
                if let Some(this) = weak_self.upgrade() {
                    this.on_methods_exported();
                }
            }),
        );
        drop(manager);
        if !exported {
            // LOG(ERROR): the callbacks could not be exported.
            return;
        }
        *self.on_ready.borrow_mut() = Some(on_ready);
    }

    /// `OnMethodsExported`: registers the exported callbacks with the manager.
    fn on_methods_exported(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.call_battery_manager_method(
            Box::new(move |result: DBusResult<u32>| {
                if let Some(this) = weak.upgrade() {
                    this.battery_callback_registered(result);
                }
            }),
            battery_manager::REGISTER_BATTERY_CALLBACK,
            (ObjectPath::new(EXPORTED_CALLBACKS_PATH),),
        );
    }

    /// `BatteryCallbackRegistered`.
    fn battery_callback_registered(&self, result: DBusResult<u32>) {
        match result {
            Err(error) => {
                // LOG(ERROR): the registration failed.
                let _ = error;
            }
            Ok(callback_id) => {
                self.battery_manager_callback_id.set(Some(callback_id));
                self.complete_init();
            }
        }
    }

    /// `BatteryCallbackUnregistered`: a failure is only logged.
    fn battery_callback_unregistered(&self, result: DBusResult<bool>) {
        if !matches!(result, Ok(true)) {
            // LOG(WARNING): failed to unregister the callback.
        }
    }

    /// `CompleteInit`: runs `on_ready` once.
    fn complete_init(&self) {
        let on_ready = self.on_ready.borrow_mut().take();
        if let Some(on_ready) = on_ready {
            on_ready();
        }
    }

    /// `CallBatteryManagerMethod`.
    fn call_battery_manager_method<R, A>(
        &self,
        callback: ResponseCallback<R>,
        member: &str,
        args: A,
    ) where
        R: DBusRead + Default + 'static,
        A: device_bluetooth_s3::floss_dbus_client::DBusWriteAll,
    {
        let bus = self.bus.borrow().clone();
        let service_name = self.service_name.borrow().clone();
        let path = self.battery_manager_adapter_path.borrow().clone();
        call_method(
            bus.as_ref(),
            &service_name,
            BATTERY_MANAGER_INTERFACE,
            &path,
            member,
            callback,
            args,
        );
    }
}

impl<L: LibDbus + 'static> FlossBatteryManagerClientObserver for FlossBatteryManagerClient<L> {
    /// `BatteryInfoUpdated`: passes the update to every observer.
    fn battery_info_updated(&self, remote_address: String, battery_set: BatterySet) {
        self.observers.notify(|observer| {
            observer.battery_info_updated(remote_address.clone(), battery_set.clone());
        });
    }
}

impl<L: LibDbus + 'static> Drop for FlossBatteryManagerClient<L> {
    fn drop(&mut self) {
        if let Some(callback_id) = self.battery_manager_callback_id.get() {
            let weak = self.self_weak.clone();
            self.call_battery_manager_method(
                Box::new(move |result: DBusResult<bool>| {
                    if let Some(this) = weak.upgrade() {
                        this.battery_callback_unregistered(result);
                    }
                }),
                battery_manager::UNREGISTER_BATTERY_CALLBACK,
                (callback_id,),
            );
        }
        if self.bus.borrow().is_some() {
            self.exported_callback_manager
                .borrow_mut()
                .unexport_callback(&ObjectPath::new(EXPORTED_CALLBACKS_PATH));
        }
    }
}

// The D-Bus types of the battery manager. The C++ code specializes the
// `FlossDBusClient` readers and writers for these types.

impl DBusType for Battery {
    fn dbus_type_info() -> DBusTypeInfo {
        DBusTypeInfo {
            dbus_signature: "a{sv}".to_string(),
            type_name: "Battery".to_string(),
        }
    }
}

impl DBusRead for Battery {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        use device_bluetooth_s3::floss_dbus_client::StructReader;
        let fields: StructReader<L, Battery> = StructReader::new(vec![
            (
                "percentage".to_string(),
                FlossDBusClient::create_field_reader(|b: &mut Battery| &mut b.percentage),
            ),
            (
                "variant".to_string(),
                FlossDBusClient::create_field_reader(|b: &mut Battery| &mut b.variant),
            ),
        ]);
        fields.read_dbus_param(reader, value)
    }
}

impl DBusWrite for Battery {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        let mut array = MessageWriter::<L>::new(None);
        writer.open_array("{sv}", &mut array);
        FlossDBusClient::write_dict_entry(&mut array, "percentage", &data.percentage);
        FlossDBusClient::write_dict_entry(&mut array, "variant", &data.variant);
        writer.close_container(&mut array);
    }
}

impl DBusType for BatterySet {
    fn dbus_type_info() -> DBusTypeInfo {
        DBusTypeInfo {
            dbus_signature: "a{sv}".to_string(),
            type_name: "BatterySet".to_string(),
        }
    }
}

impl DBusRead for BatterySet {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        use device_bluetooth_s3::floss_dbus_client::StructReader;
        let fields: StructReader<L, BatterySet> = StructReader::new(vec![
            (
                "address".to_string(),
                FlossDBusClient::create_field_reader(|s: &mut BatterySet| &mut s.address),
            ),
            (
                "source_uuid".to_string(),
                FlossDBusClient::create_field_reader(|s: &mut BatterySet| &mut s.source_uuid),
            ),
            (
                "source_info".to_string(),
                FlossDBusClient::create_field_reader(|s: &mut BatterySet| &mut s.source_info),
            ),
            (
                "batteries".to_string(),
                FlossDBusClient::create_field_reader(|s: &mut BatterySet| &mut s.batteries),
            ),
        ]);
        fields.read_dbus_param(reader, value)
    }
}

impl DBusWrite for BatterySet {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        let mut array = MessageWriter::<L>::new(None);
        writer.open_array("{sv}", &mut array);
        FlossDBusClient::write_dict_entry(&mut array, "address", &data.address);
        FlossDBusClient::write_dict_entry(&mut array, "source_uuid", &data.source_uuid);
        FlossDBusClient::write_dict_entry(&mut array, "source_info", &data.source_info);
        FlossDBusClient::write_dict_entry(&mut array, "batteries", &data.batteries);
        writer.close_container(&mut array);
    }
}

#[cfg(test)]
mod tests;
