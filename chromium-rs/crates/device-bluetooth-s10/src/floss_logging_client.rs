// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_logging_client.h` and `.cc`: the
//! client of the Floss adapter logging interface, for debug logging.

use std::cell::RefCell;
use std::rc::Rc;

use components_update_client_s1::version::Version;
use dbus_s1::libdbus::LibDbus;
use dbus_s1::object_path::ObjectPath;
use device_bluetooth_s3::floss_dbus_client::{
    adapter_logging, FlossDBusClient, ResponseCallback, Void, ADAPTER_LOGGING_INTERFACE,
};

use crate::floss_client::{call_method, FlossClientBus};

/// `floss::FlossLoggingClient`.
pub struct FlossLoggingClient<L: LibDbus + 'static> {
    /// `FlossDBusClient::version_`.
    version: RefCell<Version>,
    /// `bus_`: the bus, set by [`Self::init`].
    bus: RefCell<Option<Rc<dyn FlossClientBus<L>>>>,
    /// `logging_path_`: the D-Bus path of the logging interface of the adapter.
    logging_path: RefCell<ObjectPath>,
    /// `service_name_`.
    service_name: RefCell<String>,
}

impl<L: LibDbus + 'static> Default for FlossLoggingClient<L> {
    fn default() -> Self {
        Self::new()
    }
}

impl<L: LibDbus + 'static> FlossLoggingClient<L> {
    /// `FlossLoggingClient()`. It is not initialized until [`Self::init`].
    pub fn new() -> Self {
        Self {
            version: RefCell::new(Version::default()),
            bus: RefCell::new(None),
            logging_path: RefCell::new(ObjectPath::new("")),
            service_name: RefCell::new(String::new()),
        }
    }

    /// `FlossLoggingClient::Create()`.
    pub fn create() -> Self {
        Self::new()
    }

    /// `IsDebugEnabled`: whether debug logging is on for this adapter.
    pub fn is_debug_enabled(&self, callback: ResponseCallback<bool>) {
        self.call_adapter_logging_method(callback, adapter_logging::IS_DEBUG_ENABLED, ());
    }

    /// `SetDebugLogging`: turns debug logging on or off for this adapter. The
    /// change takes effect immediately.
    pub fn set_debug_logging(&self, callback: ResponseCallback<Void>, enabled: bool) {
        self.call_adapter_logging_method(callback, adapter_logging::SET_DEBUG_LOGGING, (enabled,));
    }

    /// `Init`: keeps the bus and the path of the adapter, and runs `on_ready`
    /// if the adapter has an object proxy. Without one, `on_ready` does not run.
    pub fn init(
        &self,
        bus: Rc<dyn FlossClientBus<L>>,
        service_name: &str,
        adapter_index: i32,
        version: Version,
        on_ready: Box<dyn FnOnce()>,
    ) {
        let logging_path = FlossDBusClient::generate_logging_path(adapter_index);
        *self.service_name.borrow_mut() = service_name.to_string();
        *self.logging_path.borrow_mut() = ObjectPath::new(logging_path.value());
        *self.version.borrow_mut() = version;

        let has_proxy = bus.has_object_proxy(service_name, &logging_path);
        *self.bus.borrow_mut() = Some(bus);
        if !has_proxy {
            // LOG(ERROR): the object proxy was null.
            return;
        }
        on_ready();
    }

    /// `CallAdapterLoggingMethod`.
    fn call_adapter_logging_method<R, A>(
        &self,
        callback: ResponseCallback<R>,
        member: &str,
        args: A,
    ) where
        R: device_bluetooth_s3::floss_dbus_client::DBusRead + Default + 'static,
        A: device_bluetooth_s3::floss_dbus_client::DBusWriteAll,
    {
        let bus = self.bus.borrow().clone();
        let service_name = self.service_name.borrow().clone();
        let logging_path = self.logging_path.borrow().clone();
        call_method(
            bus.as_ref(),
            &service_name,
            ADAPTER_LOGGING_INTERFACE,
            &logging_path,
            member,
            callback,
            args,
        );
    }
}
