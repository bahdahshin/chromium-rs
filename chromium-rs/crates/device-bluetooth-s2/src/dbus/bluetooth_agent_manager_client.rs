// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_agent_manager_client.h` and `.cc`.
//!
//! The constants of `bluetooth_agent_manager::` and
//! `bluetooth_object_manager::` come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. The values here are the BlueZ names.
//!
//! The C++ `object_proxy_` and `object_manager_` are null until `Init` runs.
//! Calling a method before that, which the C++ code does not check, gives the
//! error reply `org.chromium.Error.NoResponse` here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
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

/// `BluetoothAgentManagerClient::kNoResponseError`.
pub use crate::dbus::NO_RESPONSE_ERROR;

/// `bluetooth_agent_manager::kBluetoothAgentManagerInterface`.
pub const AGENT_MANAGER_INTERFACE: &str = "org.bluez.AgentManager1";
/// `bluetooth_agent_manager::kBluetoothAgentManagerServicePath`.
pub const AGENT_MANAGER_SERVICE_PATH: &str = "/org/bluez";
/// `bluetooth_agent_manager::kRegisterAgent`.
pub const REGISTER_AGENT: &str = "RegisterAgent";
/// `bluetooth_agent_manager::kUnregisterAgent`.
pub const UNREGISTER_AGENT: &str = "UnregisterAgent";
/// `bluetooth_agent_manager::kRequestDefaultAgent`.
pub const REQUEST_DEFAULT_AGENT: &str = "RequestDefaultAgent";

/// `BluetoothAgentManagerClient::Observer`. All methods have empty defaults.
pub trait BluetoothAgentManagerClientObserver {
    /// `AgentManagerAdded(object_path)`: the agent manager at `object_path` is
    /// added to the system.
    fn agent_manager_added(&self, _object_path: &ObjectPath) {}

    /// `AgentManagerRemoved(object_path)`: the agent manager at `object_path`
    /// is removed from the system.
    fn agent_manager_removed(&self, _object_path: &ObjectPath) {}
}

/// `BluetoothAgentManagerClient`.
pub trait BluetoothAgentManagerClient<T: Transport>: BluezDBusClient<T> {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn BluetoothAgentManagerClientObserver>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothAgentManagerClientObserver>);

    /// `RegisterAgent(agent_path, capability, callback, error_callback)`. The
    /// capability is one of the constants of `bluetooth_agent_manager::`.
    fn register_agent(
        &self,
        agent_path: &ObjectPath,
        capability: &str,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `UnregisterAgent(agent_path, callback, error_callback)`.
    fn unregister_agent(
        &self,
        agent_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `RequestDefaultAgent(agent_path, callback, error_callback)`.
    fn request_default_agent(
        &self,
        agent_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );
}

/// `BluetoothAgentManagerClientImpl`.
pub struct BluetoothAgentManagerClientImpl<T: Transport> {
    /// The weak pointer to this client, for the object manager and callbacks.
    self_weak: Weak<Self>,
    /// `object_proxy_`: set by `init`.
    object_proxy: RefCell<Option<Rc<ObjectProxy<T>>>>,
    /// `object_manager_`: set by `init`.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
    /// `observers_`.
    observers: ObserverList<dyn BluetoothAgentManagerClientObserver>,
}

impl<T: Transport + 'static> BluetoothAgentManagerClientImpl<T> {
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            object_proxy: RefCell::new(None),
            object_manager: RefCell::new(None),
            observers: ObserverList::default(),
        })
    }

    /// Calls `method_call` on the agent manager, and runs the callbacks with
    /// its reply. Without an object proxy, the call is not sent, and the
    /// error callback gets `org.chromium.Error.NoResponse`.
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

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothAgentManagerClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        *self.object_proxy.borrow_mut() = Some(bus.get_object_proxy(
            bluetooth_service_name,
            &ObjectPath::new(AGENT_MANAGER_SERVICE_PATH),
        ));
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(AGENT_MANAGER_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothAgentManagerClient<T> for BluetoothAgentManagerClientImpl<T> {
    fn add_observer(&self, observer: &Rc<dyn BluetoothAgentManagerClientObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn BluetoothAgentManagerClientObserver>) {
        self.observers.remove(observer);
    }

    fn register_agent(
        &self,
        agent_path: &ObjectPath,
        capability: &str,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = MethodCall::<T>::new(AGENT_MANAGER_INTERFACE, REGISTER_AGENT);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(agent_path);
            writer.append_string(capability);
        }
        self.call_method(&mut method_call, callback, error_callback);
    }

    fn unregister_agent(
        &self,
        agent_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = MethodCall::<T>::new(AGENT_MANAGER_INTERFACE, UNREGISTER_AGENT);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(agent_path);
        }
        self.call_method(&mut method_call, callback, error_callback);
    }

    fn request_default_agent(
        &self,
        agent_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = MethodCall::<T>::new(AGENT_MANAGER_INTERFACE, REQUEST_DEFAULT_AGENT);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(agent_path);
        }
        self.call_method(&mut method_call, callback, error_callback);
    }
}

impl<T: Transport + 'static> ObjectManagerInterface<T> for BluetoothAgentManagerClientImpl<T> {
    /// `CreateProperties(object_proxy, object_path, interface_name)`: the agent
    /// manager has no properties.
    fn create_properties(
        &self,
        object_proxy: Rc<ObjectProxy<T>>,
        _object_path: &ObjectPath,
        interface_name: &str,
    ) -> Rc<dyn PropertySetHolder<T>> {
        Rc::new(PlainPropertySet::new(object_proxy, interface_name))
    }

    /// `ObjectAdded(object_path, interface_name)`.
    fn object_added(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.agent_manager_added(object_path));
    }

    /// `ObjectRemoved(object_path, interface_name)`.
    fn object_removed(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.agent_manager_removed(object_path));
    }
}

/// `BluetoothAgentManagerClient::Create()`.
pub fn create<T: Transport + 'static>() -> Rc<dyn BluetoothAgentManagerClient<T>> {
    BluetoothAgentManagerClientImpl::<T>::new()
}
