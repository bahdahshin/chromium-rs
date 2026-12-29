// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_admin_client.h` and `.cc`: the client
//! of the Floss admin interface, for the service allowlist and the policy
//! effect of devices.
//!
//! Calls made before the callbacks are registered wait in a queue, which runs
//! once the registration succeeds.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use components_update_client_s1::version::Version;
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::MessageReader;
use dbus_s1::object_path::ObjectPath;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s3::exported_callback_manager::{ExportCallbackBus, ExportedCallbackManager};
use device_bluetooth_s3::floss_dbus_client::{
    admin, DBusRead, DBusResult, DBusType, DBusTypeInfo, FlossDBusClient, FlossDeviceId,
    ResponseCallback, StructReader, Void, ADMIN_INTERFACE,
};

use crate::floss_client::{call_method, FlossClientBus};

/// `floss::kAdminCallbackInterfaceName`.
pub const ADMIN_CALLBACK_INTERFACE_NAME: &str = "org.chromium.bluetooth.BluetoothAdmin";

/// `floss::FlossAdminClient::kExportedCallbacksPath`.
pub const EXPORTED_CALLBACKS_PATH: &str = "/org/chromium/bluetooth/admin/callback";

/// `floss::PolicyEffect`: the effect of the admin policy on one device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PolicyEffect {
    /// `service_blocked`: the UUIDs of the services that the policy blocks, as
    /// their bytes.
    pub service_blocked: Vec<Vec<u8>>,
    /// `affected`: whether the policy affects the device.
    pub affected: bool,
}

/// `floss::FlossAdminClientObserver`. The default methods do nothing.
pub trait FlossAdminClientObserver {
    /// `DevicePolicyEffectChanged`: the policy effect on `device_id` changed.
    /// `effect` is `None` when there is no effect.
    fn device_policy_effect_changed(
        &self,
        device_id: &FlossDeviceId,
        effect: Option<&PolicyEffect>,
    ) {
        let _ = (device_id, effect);
    }

    /// `ServiceAllowlistChanged`: the service allowlist changed to `allowlist`.
    fn service_allowlist_changed(&self, allowlist: &[BluetoothUuid]) {
        let _ = allowlist;
    }
}

/// `floss::FlossAdminClient`.
///
/// The client is an `Rc`, because its exported callback and its queued calls
/// hold `Weak` pointers to it.
pub struct FlossAdminClient<L: LibDbus + 'static> {
    /// The weak pointer to this client, for the bound callbacks.
    self_weak: Weak<Self>,
    /// `version_`.
    version: RefCell<Version>,
    /// `bus_`: the bus, set by [`Self::init`].
    bus: RefCell<Option<Rc<dyn FlossClientBus<L>>>>,
    /// `admin_path_`: the admin object of the adapter.
    admin_path: RefCell<ObjectPath>,
    /// `service_name_`.
    service_name: RefCell<String>,
    /// `observers_`.
    observers: ObserverList<dyn FlossAdminClientObserver>,
    /// `initialized_callbacks_`: calls that wait for the registration.
    initialized_callbacks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    /// `client_registered_`.
    client_registered: Cell<bool>,
    /// `callback_id_`: the id of the registered callback.
    callback_id: Cell<Option<u32>>,
    /// `on_ready_`: runs once the callback is registered.
    on_ready: RefCell<Option<Box<dyn FnOnce()>>>,
    /// `exported_callback_manager_`: the callbacks of the admin, which are this
    /// client.
    exported_callback_manager: RefCell<ExportedCallbackManager<L, FlossAdminClient<L>>>,
}

impl<L: LibDbus + 'static> FlossAdminClient<L> {
    /// `FlossAdminClient::Create()`.
    pub fn create() -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            version: RefCell::new(Version::default()),
            bus: RefCell::new(None),
            admin_path: RefCell::new(ObjectPath::new("")),
            service_name: RefCell::new(String::new()),
            observers: ObserverList::default(),
            initialized_callbacks: RefCell::new(VecDeque::new()),
            client_registered: Cell::new(false),
            callback_id: Cell::new(None),
            on_ready: RefCell::new(None),
            exported_callback_manager: RefCell::new(ExportedCallbackManager::new(
                admin::CALLBACK_INTERFACE,
            )),
        })
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn FlossAdminClientObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn FlossAdminClientObserver>) {
        self.observers.remove(observer);
    }

    /// `Init`: exports the callbacks and registers them with the admin. The
    /// registration runs `on_ready` when it succeeds. Without an object proxy or
    /// an exported object, nothing is registered and `on_ready` is not kept.
    pub fn init(
        self: &Rc<Self>,
        bus: Rc<dyn FlossClientBus<L>>,
        service_name: &str,
        adapter_index: i32,
        version: Version,
        on_ready: Box<dyn FnOnce()>,
    ) {
        *self.bus.borrow_mut() = Some(Rc::clone(&bus));
        let admin_path = FlossDBusClient::generate_admin_path(adapter_index);
        *self.admin_path.borrow_mut() = ObjectPath::new(admin_path.value());
        *self.service_name.borrow_mut() = service_name.to_string();
        *self.version.borrow_mut() = version;

        if !bus.has_object_proxy(service_name, &admin_path) {
            // LOG(ERROR): the object proxy was null.
            return;
        }
        let callbacks_path = ObjectPath::new(EXPORTED_CALLBACKS_PATH);
        if bus.get_exported_object(&callbacks_path).is_none() {
            // LOG(ERROR): the client callbacks could not be exported.
            return;
        }

        let export_bus: Rc<dyn ExportCallbackBus<L>> = Rc::clone(&bus) as _;
        let mut manager = self.exported_callback_manager.borrow_mut();
        manager.init(export_bus);
        manager.add_method(
            admin::ON_SERVICE_ALLOWLIST_CHANGED,
            |this: &FlossAdminClient<L>, (allowlist,): (Vec<Vec<u8>>,)| {
                this.on_service_allowlist_changed(allowlist);
            },
        );
        manager.add_method(
            admin::ON_DEVICE_POLICY_EFFECT_CHANGED,
            |this: &FlossAdminClient<L>,
             (device_id, effect): (FlossDeviceId, Option<PolicyEffect>)| {
                this.on_device_policy_effect_changed(device_id, effect);
            },
        );
        let weak_self = self.self_weak.clone();
        let exported = manager.export_callback(
            &callbacks_path,
            self.self_weak.clone(),
            Box::new(move || {
                if let Some(this) = weak_self.upgrade() {
                    this.on_methods_exported();
                }
            }),
        );
        drop(manager);
        if !exported {
            // LOG(ERROR): the admin callbacks could not be exported.
            return;
        }
        *self.on_ready.borrow_mut() = Some(on_ready);
    }

    /// `SetAllowedServices`: sets the service allowlist to `uuids`. Waits for
    /// the registration first.
    pub fn set_allowed_services(&self, callback: ResponseCallback<Void>, uuids: &[BluetoothUuid]) {
        if !self.is_client_registered() {
            let weak = self.self_weak.clone();
            let uuids = uuids.to_vec();
            self.initialized_callbacks
                .borrow_mut()
                .push_back(Box::new(move || {
                    if let Some(this) = weak.upgrade() {
                        this.set_allowed_services(callback, &uuids);
                    }
                }));
            return;
        }
        let uuids_in_bytes: Vec<Vec<u8>> = uuids.iter().map(BluetoothUuid::get_bytes).collect();
        self.call_admin_method(callback, admin::SET_ALLOWED_SERVICES, (uuids_in_bytes,));
    }

    /// `GetAllowedServices`: gets the service allowlist.
    pub fn get_allowed_services(&self, callback: ResponseCallback<Vec<BluetoothUuid>>) {
        let weak = self.self_weak.clone();
        self.call_admin_method(
            Box::new(move |result: DBusResult<Vec<Vec<u8>>>| {
                if let Some(this) = weak.upgrade() {
                    this.handle_get_allowed_services(callback, result);
                }
            }),
            admin::GET_ALLOWED_SERVICES,
            (),
        );
    }

    /// `GetDevicePolicyEffect`: gets the policy effect on `device`.
    pub fn get_device_policy_effect(
        &self,
        callback: ResponseCallback<PolicyEffect>,
        device: FlossDeviceId,
    ) {
        self.call_admin_method(callback, admin::GET_DEVICE_POLICY_EFFECT, (device,));
    }

    /// `SetSimpleSecurePairingEnabled`: enables or disables Simple Secure
    /// Pairing. Waits for the registration first.
    pub fn set_simple_secure_pairing_enabled(
        &self,
        callback: ResponseCallback<Void>,
        enable: bool,
    ) {
        if !self.is_client_registered() {
            let weak = self.self_weak.clone();
            self.initialized_callbacks
                .borrow_mut()
                .push_back(Box::new(move || {
                    if let Some(this) = weak.upgrade() {
                        this.set_simple_secure_pairing_enabled(callback, enable);
                    }
                }));
            return;
        }
        self.call_admin_method(
            callback,
            admin::SET_SIMPLE_SECURE_PAIRING_ENABLED,
            (enable,),
        );
    }

    /// `IsClientRegistered`.
    fn is_client_registered(&self) -> bool {
        self.client_registered.get()
    }

    /// `OnMethodsExported`: registers the exported callbacks with the admin.
    fn on_methods_exported(&self) {
        let weak = self.self_weak.clone();
        self.call_admin_method(
            Box::new(move |result: DBusResult<u32>| {
                if let Some(this) = weak.upgrade() {
                    this.handle_callback_registered(result);
                }
            }),
            admin::REGISTER_CALLBACK,
            (ObjectPath::new(EXPORTED_CALLBACKS_PATH),),
        );
    }

    /// `HandleCallbackRegistered`. `on_ready` runs first, and the queued calls
    /// run after it. If `on_ready` drops the last other owner of this client,
    /// nothing else runs: then this call holds the only strong pointer.
    fn handle_callback_registered(self: &Rc<Self>, result: DBusResult<u32>) {
        let callback_id = match result {
            Ok(callback_id) => callback_id,
            Err(error) => {
                // LOG(WARNING): failed to register the admin client.
                let _ = error;
                return;
            }
        };
        let on_ready = self.on_ready.borrow_mut().take();
        if let Some(on_ready) = on_ready {
            on_ready();
            if Rc::strong_count(self) == 1 {
                // The owner dropped this client in `on_ready`.
                return;
            }
        }
        self.client_registered.set(true);
        self.callback_id.set(Some(callback_id));
        loop {
            // The queue is taken one entry at a time, so a queued call that adds
            // another entry is run too.
            let next = self.initialized_callbacks.borrow_mut().pop_front();
            match next {
                Some(callback) => callback(),
                None => break,
            }
        }
    }

    /// `HandleCallbackUnregistered`: a failure is only logged.
    fn handle_callback_unregistered(&self, result: DBusResult<bool>) {
        if !matches!(result, Ok(true)) {
            // LOG(WARNING): failed to unregister the callback.
        }
    }

    /// `HandleGetAllowedServices`. An error from the admin is passed on as an
    /// error. On an error no value is read here.
    fn handle_get_allowed_services(
        &self,
        callback: ResponseCallback<Vec<BluetoothUuid>>,
        result: DBusResult<Vec<Vec<u8>>>,
    ) {
        match result {
            Ok(uuids_in_bytes) => {
                let uuids = uuids_in_bytes
                    .iter()
                    .map(|bytes| BluetoothUuid::from_uuid_bytes(bytes))
                    .collect();
                callback(Ok(uuids));
            }
            Err(error) => callback(Err(error)),
        }
    }

    /// `OnServiceAllowlistChanged`: passes the new allowlist to the observers.
    fn on_service_allowlist_changed(&self, allowlist: Vec<Vec<u8>>) {
        let uuids: Vec<BluetoothUuid> = allowlist
            .iter()
            .map(|bytes| BluetoothUuid::from_uuid_bytes(bytes))
            .collect();
        self.observers.notify(|observer| {
            observer.service_allowlist_changed(&uuids);
        });
    }

    /// `OnDevicePolicyEffectChanged`: passes the new effect to the observers.
    fn on_device_policy_effect_changed(
        &self,
        device_id: FlossDeviceId,
        effect: Option<PolicyEffect>,
    ) {
        self.observers.notify(|observer| {
            observer.device_policy_effect_changed(&device_id, effect.as_ref());
        });
    }

    /// `CallAdminMethod`.
    fn call_admin_method<R, A>(&self, callback: ResponseCallback<R>, member: &str, args: A)
    where
        R: DBusRead + Default + 'static,
        A: device_bluetooth_s3::floss_dbus_client::DBusWriteAll,
    {
        let bus = self.bus.borrow().clone();
        let service_name = self.service_name.borrow().clone();
        let admin_path = self.admin_path.borrow().clone();
        call_method(
            bus.as_ref(),
            &service_name,
            ADMIN_INTERFACE,
            &admin_path,
            member,
            callback,
            args,
        );
    }
}

impl<L: LibDbus + 'static> Drop for FlossAdminClient<L> {
    fn drop(&mut self) {
        if let Some(callback_id) = self.callback_id.get() {
            let weak = self.self_weak.clone();
            self.call_admin_method(
                Box::new(move |result: DBusResult<bool>| {
                    if let Some(this) = weak.upgrade() {
                        this.handle_callback_unregistered(result);
                    }
                }),
                admin::UNREGISTER_CALLBACK,
                (callback_id,),
            );
        }
        if self.bus.borrow().is_some() {
            self.exported_callback_manager
                .borrow_mut()
                .unexport_callback(&ObjectPath::new(EXPORTED_CALLBACKS_PATH));
            self.client_registered.set(false);
            self.initialized_callbacks.borrow_mut().clear();
        }
    }
}

// The D-Bus types of the admin client. The C++ code reads `PolicyEffect` from
// a dictionary, and writes nothing of it.

impl DBusType for PolicyEffect {
    fn dbus_type_info() -> DBusTypeInfo {
        DBusTypeInfo {
            dbus_signature: "a{sv}".to_string(),
            type_name: "PolicyEffect".to_string(),
        }
    }
}

impl DBusRead for PolicyEffect {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let fields: StructReader<L, PolicyEffect> = StructReader::new(vec![
            (
                "service_blocked".to_string(),
                FlossDBusClient::create_field_reader(|e: &mut PolicyEffect| &mut e.service_blocked),
            ),
            (
                "affected".to_string(),
                FlossDBusClient::create_field_reader(|e: &mut PolicyEffect| &mut e.affected),
            ),
        ]);
        fields.read_dbus_param(reader, value)
    }
}

#[cfg(test)]
mod tests;
