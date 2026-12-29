// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/bus.h` and `dbus/bus.cc`.
//!
//! [`Bus`] holds the connection to D-Bus, the object proxies, the exported
//! objects and the object managers. Its methods that libdbus runs are on
//! the D-Bus task runner, and the rest are on the origin task runner. The
//! two are [`chromium_base::task::TaskQueue`]s. Both may be the same queue.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use dbus_s1::error::Error;
use dbus_s1::message::{Message, MessageReader, MessageWriter, MethodCall, Response, Signal};
use dbus_s1::object_path::ObjectPath;

use crate::object_proxy::ObjectProxy;
use crate::transport::{
    is_signal, BusKind, ConnectionHooks, ExportedObject, FilterKey, HandlerResult, ObjectManager,
    ObjectPathVTable, Transport, DBUS_INTERFACE_DBUS, DBUS_INTERFACE_LOCAL,
    DBUS_NAME_FLAG_ALLOW_REPLACEMENT, DBUS_NAME_FLAG_DO_NOT_QUEUE, DBUS_NAME_FLAG_REPLACE_EXISTING,
    DBUS_RELEASE_NAME_REPLY_NON_EXISTENT, DBUS_RELEASE_NAME_REPLY_RELEASED,
    DBUS_REQUEST_NAME_REPLY_PRIMARY_OWNER, DBUS_SERVICE_DBUS, DBUS_WATCH_READABLE,
    DBUS_WATCH_WRITABLE,
};

/// The `DBUS_INTERFACE_LOCAL` `Disconnected` signal.
const DISCONNECTED_SIGNAL: &str = "Disconnected";
const DISCONNECTED_MATCH_RULE: &str = "type='signal', path='/org/freedesktop/DBus/Local',interface='org.freedesktop.DBus.Local', member='Disconnected'";
const NAME_OWNER_CHANGED_SIGNAL: &str = "NameOwnerChanged";
const SERVICE_NAME_OWNER_CHANGE_MATCH_RULE: &str = "type='signal',interface='org.freedesktop.DBus',member='NameOwnerChanged',path='/org/freedesktop/DBus',sender='org.freedesktop.DBus',arg0='{}'";

/// Returns the error of a libdbus call, or an empty error if libdbus set none.
/// This is `ToError()` in the C++ code.
fn to_error(error: Option<Error>) -> Error {
    error.unwrap_or_default()
}

/// Identifies the filter that the bus installs for a disconnection.
const FILTER_CONNECTION_DISCONNECTED: usize = 1;
/// Identifies the filter that the bus installs for owner changes.
const FILTER_SERVICE_OWNER_CHANGED: usize = 2;

/// Called when an ownership request is complete, with the service name and
/// whether ownership was obtained.
pub type OnOwnershipCallback = Box<dyn FnOnce(&str, bool)>;
/// Called when GetServiceOwner() completes, with the service owner.
pub type GetServiceOwnerCallback = Box<dyn FnOnce(&str)>;
/// Called when a service owner changes, with the new owner.
pub type ServiceOwnerChangeCallback = Rc<dyn Fn(&str)>;

/// Specifies the bus type. CUSTOM_ADDRESS connects to the address in
/// [`Options::address`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusType {
    /// `SESSION`, which is `DBUS_BUS_SESSION`.
    Session,
    /// `SYSTEM`, which is `DBUS_BUS_SYSTEM`.
    System,
    /// `CUSTOM_ADDRESS`.
    CustomAddress,
}

/// Specifies the connection type. Private connections are not shared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionType {
    /// `PRIVATE`.
    Private,
    /// `SHARED`.
    Shared,
}

/// Specifies whether GetServiceOwnerAndBlock reports or suppresses errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GetServiceOwnerOption {
    /// `REPORT_ERRORS`.
    ReportErrors,
    /// `SUPPRESS_ERRORS`.
    SuppressErrors,
}

/// Specifies service ownership options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceOwnershipOptions {
    /// `REQUIRE_PRIMARY`.
    RequirePrimary,
    /// `REQUIRE_PRIMARY_ALLOW_REPLACEMENT`.
    RequirePrimaryAllowReplacement,
}

impl ServiceOwnershipOptions {
    /// Returns the `DBUS_NAME_FLAG_*` bits of the option.
    pub fn flags(self) -> i32 {
        let required = DBUS_NAME_FLAG_DO_NOT_QUEUE | DBUS_NAME_FLAG_REPLACE_EXISTING;
        match self {
            ServiceOwnershipOptions::RequirePrimary => required,
            ServiceOwnershipOptions::RequirePrimaryAllowReplacement => {
                required | DBUS_NAME_FLAG_ALLOW_REPLACEMENT
            }
        }
    }
}

/// Options used to create a [`Bus`].
pub struct Options {
    /// The bus to connect to.
    pub bus_type: BusType,
    /// Whether the connection is private.
    pub connection_type: ConnectionType,
    /// If set, the bus runs D-Bus operations on this task runner.
    pub dbus_task_runner: Option<TaskQueue>,
    /// The task runner that the origin thread uses. The C++ code takes it
    /// from the current default task runner when the bus is made.
    pub origin_task_runner: Option<TaskQueue>,
    /// The D-Bus server address for [`BusType::CustomAddress`].
    pub address: String,
    /// Called on the origin task runner when the connection is lost.
    pub disconnected_callback: Option<Box<dyn FnOnce()>>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            bus_type: BusType::Session,
            connection_type: ConnectionType::Private,
            dbus_task_runner: None,
            origin_task_runner: None,
            address: String::new(),
            disconnected_callback: None,
        }
    }
}

/// A watch that libdbus gave the bus, and the file descriptor watchers that
/// are running for it. `Watch` in the C++ code.
struct Watch<T: Transport> {
    raw: T::Watch,
    read_watcher: Option<T::FdWatch>,
    write_watcher: Option<T::FdWatch>,
}

impl<T: Transport> Watch<T> {
    fn new(raw: T::Watch) -> Self {
        Self {
            raw,
            read_watcher: None,
            write_watcher: None,
        }
    }

    fn is_ready_to_be_watched(&self) -> bool {
        T::watch_enabled(&self.raw)
    }

    fn start_watching(&mut self) {
        let fd = T::watch_unix_fd(&self.raw);
        let flags = T::watch_flags(&self.raw);
        if flags & DBUS_WATCH_READABLE != 0 {
            self.read_watcher = Some(T::watch_fd(
                fd,
                false,
                self.on_file_ready(DBUS_WATCH_READABLE),
            ));
        }
        if flags & DBUS_WATCH_WRITABLE != 0 {
            self.write_watcher = Some(T::watch_fd(
                fd,
                true,
                self.on_file_ready(DBUS_WATCH_WRITABLE),
            ));
        }
    }

    fn stop_watching(&mut self) {
        self.read_watcher = None;
        self.write_watcher = None;
    }

    /// Returns the callback that hands a ready file descriptor to libdbus.
    fn on_file_ready(&self, flags: u32) -> Rc<dyn Fn()> {
        let raw = self.raw.clone();
        Rc::new(move || {
            T::watch_handle(&raw, flags);
        })
    }
}

/// A timeout that libdbus gave the bus. `Timeout` in the C++ code.
pub(crate) struct Timeout<T: Transport> {
    raw: T::Timeout,
    /// Counts the stops. A check that an earlier start posted does nothing
    /// once the count has moved on, as the weak pointer of the C++ code does.
    /// Every check posted since the last stop is cancelled at once.
    generation: Rc<Cell<u64>>,
}

impl<T: Transport> Timeout<T> {
    pub(crate) fn new(raw: T::Timeout) -> Self {
        Self {
            raw,
            generation: Rc::new(Cell::new(0)),
        }
    }

    pub(crate) fn is_ready_to_be_monitored(&self) -> bool {
        T::timeout_enabled(&self.raw)
    }

    pub(crate) fn start_monitoring(&mut self, bus: &Bus<T>) {
        let Some(queue) = bus.get_dbus_task_runner() else {
            return;
        };
        let raw = self.raw.clone();
        let generation = self.generation.clone();
        let started = generation.get();
        queue.post_delayed(self.get_interval(), move || {
            if generation.get() == started {
                Self::handle_timeout(&raw);
            }
        });
    }

    /// Runs when the timeout is due. `HandleTimeout` in the C++ code.
    fn handle_timeout(raw: &T::Timeout) {
        T::timeout_handle(raw);
    }

    pub(crate) fn stop_monitoring(&mut self) {
        self.generation.set(self.generation.get().wrapping_add(1));
    }

    fn get_interval(&self) -> TimeDelta {
        TimeDelta::from_millis(T::timeout_interval_ms(&self.raw))
    }
}

impl<T: Transport> Drop for Timeout<T> {
    fn drop(&mut self) {
        // Stopping here means that a check posted for this timeout cannot run
        // after it is freed, as the weak pointer does in C++.
        self.stop_monitoring();
    }
}

/// The hooks that libdbus calls. They hold the bus weakly, since the bus holds
/// the connection that calls them.
struct BusHooks<T: Transport> {
    bus: Weak<Bus<T>>,
}

impl<T: Transport> ConnectionHooks<T> for BusHooks<T> {
    fn add_watch(&self, watch: T::Watch) -> bool {
        self.bus
            .upgrade()
            .is_some_and(|bus| bus.on_add_watch(watch))
    }

    fn remove_watch(&self, watch: T::Watch) {
        if let Some(bus) = self.bus.upgrade() {
            bus.on_remove_watch(watch);
        }
    }

    fn toggle_watch(&self, watch: T::Watch) {
        if let Some(bus) = self.bus.upgrade() {
            bus.on_toggle_watch(watch);
        }
    }

    fn add_timeout(&self, timeout: T::Timeout) -> bool {
        self.bus
            .upgrade()
            .is_some_and(|bus| bus.on_add_timeout(timeout))
    }

    fn remove_timeout(&self, timeout: T::Timeout) {
        if let Some(bus) = self.bus.upgrade() {
            bus.on_remove_timeout(timeout);
        }
    }

    fn toggle_timeout(&self, timeout: T::Timeout) {
        if let Some(bus) = self.bus.upgrade() {
            bus.on_toggle_timeout(timeout);
        }
    }

    fn dispatch_status_changed(&self) {
        if let Some(bus) = self.bus.upgrade() {
            bus.on_dispatch_status_changed();
        }
    }
}

/// Bus is used to establish a connection with D-Bus, create object proxies, and
/// export objects. It is always held in an `Rc`, since callbacks refer to it.
///
/// The bus must be shut down with [`Bus::shutdown_and_block`] or
/// [`Bus::shutdown_on_dbus_thread_and_block`] before it is dropped.
pub struct Bus<T: Transport> {
    self_weak: Weak<Self>,
    bus_type: BusType,
    connection_type: ConnectionType,
    dbus_task_runner: Option<TaskQueue>,
    origin_task_runner: Option<TaskQueue>,
    on_shutdown_signaled: Cell<bool>,
    connection: RefCell<Option<Rc<T::Connection>>>,
    owned_service_names: RefCell<BTreeSet<String>>,
    match_rules_added: RefCell<BTreeMap<String, i32>>,
    registered_object_paths: RefCell<BTreeSet<ObjectPath>>,
    filter_functions_added: RefCell<BTreeSet<FilterKey>>,
    object_proxy_table: RefCell<BTreeMap<(String, i32), Rc<ObjectProxy<T>>>>,
    exported_object_table: RefCell<BTreeMap<ObjectPath, Rc<dyn ExportedObject>>>,
    object_manager_table: RefCell<BTreeMap<String, Rc<dyn ObjectManager>>>,
    service_owner_changed_listener_map: RefCell<BTreeMap<String, Vec<ServiceOwnerChangeCallback>>>,
    async_operations_set_up: Cell<bool>,
    shutting_down: Cell<bool>,
    shutdown_completed: Cell<bool>,
    watches: RefCell<BTreeMap<usize, Watch<T>>>,
    timeouts: RefCell<BTreeMap<usize, Timeout<T>>>,
    num_pending_watches: Cell<i64>,
    num_pending_timeouts: Cell<i64>,
    address: String,
    on_disconnected: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl<T: Transport> Bus<T> {
    /// Creates a Bus object. The connection is made when [`Bus::connect`] is
    /// called.
    ///
    /// The C++ constructor also initializes libdbus for threads. This port does
    /// not use threads in libdbus, so nothing is done for that.
    pub fn new(options: Options) -> Rc<Self> {
        let Options {
            bus_type,
            connection_type,
            dbus_task_runner,
            origin_task_runner,
            address,
            disconnected_callback,
        } = options;
        Rc::new_cyclic(|weak| Self {
            self_weak: weak.clone(),
            bus_type,
            connection_type,
            dbus_task_runner,
            origin_task_runner,
            on_shutdown_signaled: Cell::new(false),
            connection: RefCell::new(None),
            owned_service_names: RefCell::new(BTreeSet::new()),
            match_rules_added: RefCell::new(BTreeMap::new()),
            registered_object_paths: RefCell::new(BTreeSet::new()),
            filter_functions_added: RefCell::new(BTreeSet::new()),
            object_proxy_table: RefCell::new(BTreeMap::new()),
            exported_object_table: RefCell::new(BTreeMap::new()),
            object_manager_table: RefCell::new(BTreeMap::new()),
            service_owner_changed_listener_map: RefCell::new(BTreeMap::new()),
            async_operations_set_up: Cell::new(false),
            shutting_down: Cell::new(false),
            shutdown_completed: Cell::new(false),
            watches: RefCell::new(BTreeMap::new()),
            timeouts: RefCell::new(BTreeMap::new()),
            num_pending_watches: Cell::new(0),
            num_pending_timeouts: Cell::new(0),
            address,
            on_disconnected: RefCell::new(disconnected_callback),
        })
    }

    /// Gets the object proxy for the given service name and the object path.
    /// The bus keeps it, so the returned value is a copy of the handle.
    /// Returns an existing object proxy if there is one. Never fails.
    pub fn get_object_proxy(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
    ) -> Rc<ObjectProxy<T>> {
        self.get_object_proxy_with_options(
            service_name,
            object_path,
            ObjectProxy::<T>::DEFAULT_OPTIONS,
        )
    }

    /// Same as [`Bus::get_object_proxy`], but also takes a bitfield of
    /// [`ObjectProxy`] options.
    pub fn get_object_proxy_with_options(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
        options: i32,
    ) -> Rc<ObjectProxy<T>> {
        self.assert_on_origin_thread();
        let key = (format!("{}{}", service_name, object_path.value()), options);
        if let Some(proxy) = self.object_proxy_table.borrow().get(&key) {
            return proxy.clone();
        }
        let object_proxy = ObjectProxy::new(self, service_name, object_path, options);
        self.object_proxy_table
            .borrow_mut()
            .insert(key, object_proxy.clone());
        object_proxy
    }

    /// Removes the object proxy for the given service name and the object path,
    /// and calls `callback` once it is detached. Returns false if there is none.
    pub fn remove_object_proxy(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
        callback: Box<dyn FnOnce()>,
    ) -> bool {
        self.remove_object_proxy_with_options(
            service_name,
            object_path,
            ObjectProxy::<T>::DEFAULT_OPTIONS,
            callback,
        )
    }

    /// Same as [`Bus::remove_object_proxy`], but also takes a bitfield of
    /// [`ObjectProxy`] options.
    pub fn remove_object_proxy_with_options(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
        options: i32,
        callback: Box<dyn FnOnce()>,
    ) -> bool {
        self.assert_on_origin_thread();
        let key = (format!("{}{}", service_name, object_path.value()), options);
        let removed = self.object_proxy_table.borrow_mut().remove(&key);
        let Some(object_proxy) = removed else {
            return false;
        };
        let this = self.clone();
        self.post_to_dbus(move || this.remove_object_proxy_internal(object_proxy, callback));
        true
    }

    fn remove_object_proxy_internal(
        &self,
        object_proxy: Rc<ObjectProxy<T>>,
        callback: Box<dyn FnOnce()>,
    ) {
        self.assert_on_dbus_thread();
        object_proxy.detach();
        self.post_to_origin(callback);
    }

    /// Gets the exported object for the given object path. Returns an existing
    /// exported object if the bus has one.
    pub fn get_exported_object(
        self: &Rc<Self>,
        object_path: &ObjectPath,
    ) -> Rc<dyn ExportedObject> {
        self.assert_on_origin_thread();
        if let Some(exported) = self.exported_object_table.borrow().get(object_path) {
            return exported.clone();
        }
        let exported = T::new_exported_object(self, object_path);
        self.exported_object_table
            .borrow_mut()
            .insert(object_path.clone(), exported.clone());
        exported
    }

    /// Unregisters the exported object for the given object path.
    pub fn unregister_exported_object(self: &Rc<Self>, object_path: &ObjectPath) {
        self.assert_on_origin_thread();
        let removed = self.exported_object_table.borrow_mut().remove(object_path);
        let Some(exported_object) = removed else {
            return;
        };
        let this = self.clone();
        self.post_to_dbus(move || this.unregister_exported_object_internal(exported_object));
    }

    fn unregister_exported_object_internal(&self, exported_object: Rc<dyn ExportedObject>) {
        self.assert_on_dbus_thread();
        exported_object.unregister();
    }

    /// Gets the object manager for the remote object `object_path` of the
    /// service `service_name`. Returns an existing object manager if there is one.
    pub fn get_object_manager(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
    ) -> Rc<dyn ObjectManager> {
        self.assert_on_origin_thread();
        let key = format!("{}{}", service_name, object_path.value());
        if let Some(manager) = self.object_manager_table.borrow().get(&key) {
            return manager.clone();
        }
        let object_manager = T::new_object_manager(self, service_name, object_path);
        self.object_manager_table
            .borrow_mut()
            .insert(key, object_manager.clone());
        object_manager
    }

    /// Unregisters the object manager for the remote object `object_path` of the
    /// service `service_name`. Calls `callback` once the match rules are gone.
    /// Returns false if there is none, and then `callback` is not called.
    pub fn remove_object_manager(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
        callback: Box<dyn FnOnce()>,
    ) -> bool {
        self.assert_on_origin_thread();
        let key = format!("{}{}", service_name, object_path.value());
        let removed = self.object_manager_table.borrow_mut().remove(&key);
        let Some(object_manager) = removed else {
            return false;
        };
        let this = self.clone();
        self.post_to_dbus(move || this.remove_object_manager_internal(object_manager, callback));
        true
    }

    fn remove_object_manager_internal(
        self: &Rc<Self>,
        object_manager: Rc<dyn ObjectManager>,
        callback: Box<dyn FnOnce()>,
    ) {
        self.assert_on_dbus_thread();
        object_manager.clean_up();
        let this = self.clone();
        self.post_to_origin(move || {
            this.remove_object_manager_internal_helper(object_manager, callback)
        });
    }

    fn remove_object_manager_internal_helper(
        &self,
        object_manager: Rc<dyn ObjectManager>,
        callback: Box<dyn FnOnce()>,
    ) {
        self.assert_on_origin_thread();
        drop(object_manager);
        callback();
    }

    /// Connects to D-Bus. Returns true if the bus is connected already.
    pub fn connect(&self) -> bool {
        self.assert_on_dbus_thread();
        if self.connection.borrow().is_some() {
            return true;
        }
        let private = self.connection_type == ConnectionType::Private;
        let connection = if self.bus_type == BusType::CustomAddress {
            T::connection_open(&self.address, private)
        } else {
            let kind = match self.bus_type {
                BusType::System => BusKind::System,
                _ => BusKind::Session,
            };
            T::bus_get(kind, private)
        };
        let Ok(connection) = connection else {
            return false;
        };
        let connection = Rc::new(connection);
        *self.connection.borrow_mut() = Some(connection.clone());
        if self.bus_type == BusType::CustomAddress && T::bus_register(&connection).is_err() {
            return false;
        }
        T::set_exit_on_disconnect(&connection, false);
        self.add_filter_function(
            (FILTER_CONNECTION_DISCONNECTED, self.self_addr()),
            self.make_filter(Self::on_connection_disconnected_filter),
        );
        let mut error = Error::default();
        self.add_match(DISCONNECTED_MATCH_RULE, &mut error);
        true
    }

    /// Closes the private connection. Only for private connections.
    pub fn close_private_connection(&self) {
        self.assert_on_dbus_thread();
        debug_assert_eq!(self.connection_type, ConnectionType::Private);
        if let Some(connection) = self.conn() {
            T::close(&connection);
        }
    }

    /// Shuts down the bus and blocks until it is done. This can be called more
    /// than once, and the second call does nothing.
    pub fn shutdown_and_block(&self) {
        self.assert_on_dbus_thread();
        if self.shutdown_completed.get() {
            return;
        }
        self.shutting_down.set(true);
        let exported: Vec<Rc<dyn ExportedObject>> = self
            .exported_object_table
            .borrow()
            .values()
            .cloned()
            .collect();
        for exported_object in exported {
            exported_object.unregister();
        }
        let service_names: Vec<String> =
            self.owned_service_names.borrow().iter().cloned().collect();
        for service_name in service_names {
            self.release_ownership(&service_name);
        }
        let object_proxies: Vec<Rc<ObjectProxy<T>>> =
            self.object_proxy_table.borrow().values().cloned().collect();
        for object_proxy in object_proxies {
            object_proxy.detach();
        }
        let object_managers: Vec<Rc<dyn ObjectManager>> = self
            .object_manager_table
            .borrow()
            .values()
            .cloned()
            .collect();
        for object_manager in object_managers {
            object_manager.clean_up();
        }
        self.object_proxy_table.borrow_mut().clear();
        self.exported_object_table.borrow_mut().clear();
        if self.conn().is_some() {
            self.remove_filter_function((FILTER_CONNECTION_DISCONNECTED, self.self_addr()));
            let mut error = Error::default();
            self.remove_match(DISCONNECTED_MATCH_RULE, &mut error);
            if self.connection_type == ConnectionType::Private {
                self.close_private_connection();
            }
        }
        *self.connection.borrow_mut() = None;
        self.shutdown_completed.set(true);
    }

    /// Runs [`Bus::shutdown_and_block`] on the D-Bus task runner and waits for it.
    /// Returns false if the shutdown did not finish.
    ///
    /// The port runs on one thread, so the D-Bus task runs here, and the wait
    /// is over when it returns.
    pub fn shutdown_on_dbus_thread_and_block(&self) -> bool {
        self.assert_on_origin_thread();
        debug_assert!(self.dbus_task_runner.is_some());
        self.shutdown_on_dbus_thread_and_block_internal();
        self.on_shutdown_signaled.get()
    }

    fn shutdown_on_dbus_thread_and_block_internal(&self) {
        self.assert_on_dbus_thread();
        self.shutdown_and_block();
        self.on_shutdown_signaled.set(true);
    }

    /// Requests ownership of a service name. `on_ownership_callback` is called
    /// on the origin task runner with the result.
    pub fn request_ownership(
        self: &Rc<Self>,
        service_name: &str,
        options: ServiceOwnershipOptions,
        on_ownership_callback: OnOwnershipCallback,
    ) {
        self.assert_on_origin_thread();
        let this = self.clone();
        let service_name = service_name.to_string();
        self.post_to_dbus(move || {
            this.request_ownership_internal(&service_name, options, on_ownership_callback)
        });
    }

    fn request_ownership_internal(
        self: &Rc<Self>,
        service_name: &str,
        options: ServiceOwnershipOptions,
        on_ownership_callback: OnOwnershipCallback,
    ) {
        self.assert_on_dbus_thread();
        let mut success = self.connect();
        if success {
            success = self.request_ownership_and_block(service_name, options);
        }
        let name = service_name.to_string();
        self.post_to_origin(move || on_ownership_callback(&name, success));
    }

    /// Requests ownership of a service name and blocks until it is answered.
    pub fn request_ownership_and_block(
        &self,
        service_name: &str,
        options: ServiceOwnershipOptions,
    ) -> bool {
        self.assert_on_dbus_thread();
        if self.owned_service_names.borrow().contains(service_name) {
            return true;
        }
        let Some(connection) = self.conn() else {
            return false;
        };
        let result = T::request_name(&connection, service_name, options.flags());
        if result != DBUS_REQUEST_NAME_REPLY_PRIMARY_OWNER {
            return false;
        }
        self.owned_service_names
            .borrow_mut()
            .insert(service_name.to_string());
        true
    }

    /// Releases ownership of a service name. Returns false if the bus does not own it.
    pub fn release_ownership(&self, service_name: &str) -> bool {
        self.assert_on_dbus_thread();
        if !self.owned_service_names.borrow().contains(service_name) {
            return false;
        }
        let Some(connection) = self.conn() else {
            return false;
        };
        let result = T::release_name(&connection, service_name);
        if result == DBUS_RELEASE_NAME_REPLY_RELEASED
            || result == DBUS_RELEASE_NAME_REPLY_NON_EXISTENT
        {
            self.owned_service_names.borrow_mut().remove(service_name);
            true
        } else {
            false
        }
    }

    /// Sets up the watch, timeout and dispatch hooks of the connection.
    pub fn set_up_async_operations(&self) -> bool {
        self.assert_on_dbus_thread();
        if self.async_operations_set_up.get() {
            return true;
        }
        self.process_all_incoming_data_if_any();
        let Some(connection) = self.conn() else {
            return false;
        };
        let hooks: Rc<dyn ConnectionHooks<T>> = Rc::new(BusHooks {
            bus: self.self_weak.clone(),
        });
        T::set_connection_hooks(&connection, hooks);
        self.async_operations_set_up.set(true);
        true
    }

    /// Sends a message and blocks until the reply comes back.
    pub fn send_with_reply_and_block(
        &self,
        request: &T::Message,
        timeout_ms: i32,
    ) -> Result<Box<Response<T>>, Error> {
        self.assert_on_dbus_thread();
        let Some(connection) = self.conn() else {
            return Err(Error::default());
        };
        T::send_with_reply_and_block(&connection, request, timeout_ms)
            .map(Response::from_raw_message)
            .map_err(to_error)
    }

    /// Sends a message and returns the pending call, which is null if the
    /// connection is closed. The C++ code returns it as an out parameter.
    pub fn send_with_reply(&self, request: &T::Message, timeout_ms: i32) -> Option<T::PendingCall> {
        self.assert_on_dbus_thread();
        let connection = self.conn()?;
        T::send_with_reply(&connection, request, timeout_ms)
    }

    /// Sends a message, and sets `serial` to its serial number if given.
    pub fn send(&self, request: &T::Message, serial: Option<&mut u32>) {
        self.assert_on_dbus_thread();
        let Some(connection) = self.conn() else {
            return;
        };
        let sent = T::send(&connection, request);
        if let (Some(serial), Some(sent)) = (serial, sent) {
            *serial = sent;
        }
    }

    /// Adds a filter. Does nothing if a filter with the same key is there.
    pub fn add_filter_function(
        &self,
        key: FilterKey,
        filter: Rc<dyn Fn(&T::Message) -> HandlerResult>,
    ) {
        self.assert_on_dbus_thread();
        let Some(connection) = self.conn() else {
            return;
        };
        if self.filter_functions_added.borrow().contains(&key) {
            return;
        }
        T::add_filter(&connection, key, filter);
        self.filter_functions_added.borrow_mut().insert(key);
    }

    /// Removes a filter. Does nothing if there is no filter with the key.
    pub fn remove_filter_function(&self, key: FilterKey) {
        self.assert_on_dbus_thread();
        let Some(connection) = self.conn() else {
            return;
        };
        if !self.filter_functions_added.borrow().contains(&key) {
            return;
        }
        T::remove_filter(&connection, key);
        self.filter_functions_added.borrow_mut().remove(&key);
    }

    /// Adds a match rule. A rule that is added twice is counted, and removed
    /// once it has been removed as many times. `error` is set on failure.
    pub fn add_match(&self, match_rule: &str, error: &mut Error) {
        self.assert_on_dbus_thread();
        let Some(connection) = self.conn() else {
            return;
        };
        let already_added = {
            let mut rules = self.match_rules_added.borrow_mut();
            match rules.get_mut(match_rule) {
                Some(count) => {
                    *count += 1;
                    true
                }
                None => false,
            }
        };
        if already_added {
            return;
        }
        if let Err(dbus_error) = T::add_match(&connection, match_rule) {
            if dbus_error.is_valid() {
                *error = dbus_error;
            }
        }
        self.match_rules_added
            .borrow_mut()
            .insert(match_rule.to_string(), 1);
    }

    /// Removes a match rule. Returns false if the rule was never added.
    pub fn remove_match(&self, match_rule: &str, error: &mut Error) -> bool {
        self.assert_on_dbus_thread();
        let Some(connection) = self.conn() else {
            return false;
        };
        let last = {
            let mut rules = self.match_rules_added.borrow_mut();
            let Some(count) = rules.get_mut(match_rule) else {
                return false;
            };
            *count -= 1;
            *count == 0
        };
        if last {
            let result = T::remove_match(&connection, match_rule);
            if !self.shutting_down.get() {
                if let Err(dbus_error) = result {
                    if dbus_error.is_valid() {
                        *error = dbus_error;
                    }
                }
            }
            self.match_rules_added.borrow_mut().remove(match_rule);
        }
        true
    }

    /// Registers an object path, with `vtable` for its messages.
    pub fn try_register_object_path(
        &self,
        object_path: &ObjectPath,
        vtable: Rc<dyn ObjectPathVTable<T>>,
        error: &mut Error,
    ) -> bool {
        self.try_register_object_path_internal(object_path, vtable, error, false)
    }

    /// Registers a fallback for object paths that are not registered.
    pub fn try_register_fallback(
        &self,
        object_path: &ObjectPath,
        vtable: Rc<dyn ObjectPathVTable<T>>,
        error: &mut Error,
    ) -> bool {
        self.try_register_object_path_internal(object_path, vtable, error, true)
    }

    fn try_register_object_path_internal(
        &self,
        object_path: &ObjectPath,
        vtable: Rc<dyn ObjectPathVTable<T>>,
        error: &mut Error,
        fallback: bool,
    ) -> bool {
        self.assert_on_dbus_thread();
        let Some(connection) = self.conn() else {
            return false;
        };
        if self.registered_object_paths.borrow().contains(object_path) {
            return false;
        }
        match T::try_register_object_path(&connection, object_path.value(), vtable, fallback) {
            Ok(()) => {
                self.registered_object_paths
                    .borrow_mut()
                    .insert(object_path.clone());
                true
            }
            Err(dbus_error) => {
                if dbus_error.is_valid() {
                    *error = dbus_error;
                }
                false
            }
        }
    }

    /// Unregisters an object path. Does nothing if it is not registered.
    pub fn unregister_object_path(&self, object_path: &ObjectPath) {
        self.assert_on_dbus_thread();
        let Some(connection) = self.conn() else {
            return;
        };
        if !self.registered_object_paths.borrow().contains(object_path) {
            return;
        }
        T::unregister_object_path(&connection, object_path.value());
        self.registered_object_paths
            .borrow_mut()
            .remove(object_path);
    }

    fn process_all_incoming_data_if_any(&self) {
        self.assert_on_dbus_thread();
        let Some(connection) = self.conn() else {
            return;
        };
        if T::dispatch_status_data_remains(&connection) {
            while T::dispatch(&connection) {}
        }
    }

    /// Returns the task runner for D-Bus operations: the D-Bus task runner if
    /// there is one, else the origin task runner.
    pub fn get_dbus_task_runner(&self) -> Option<TaskQueue> {
        self.dbus_task_runner
            .clone()
            .or_else(|| self.origin_task_runner.clone())
    }

    /// Returns the task runner of the origin thread.
    pub fn get_origin_task_runner(&self) -> Option<TaskQueue> {
        self.origin_task_runner.clone()
    }

    /// Returns true if D-Bus operations run on their own task runner.
    pub fn has_dbus_thread(&self) -> bool {
        self.dbus_task_runner.is_some()
    }

    /// Checks that the caller is on the origin thread.
    ///
    /// The port runs on one thread, so this check always passes.
    pub fn assert_on_origin_thread(&self) {}

    /// Checks that the caller is on the D-Bus thread.
    ///
    /// The port runs on one thread, so this check always passes.
    pub fn assert_on_dbus_thread(&self) {}

    /// Returns the owner of a service name, or an empty string if there is none.
    pub fn get_service_owner_and_block(
        &self,
        service_name: &str,
        options: GetServiceOwnerOption,
    ) -> String {
        self.assert_on_dbus_thread();
        let mut get_name_owner_call = MethodCall::<T>::new("org.freedesktop.DBus", "GetNameOwner");
        {
            let mut writer = MessageWriter::new(Some(&mut *get_name_owner_call));
            writer.append_string(service_name);
        }
        let object_path = ObjectPath::new("/org/freedesktop/DBus");
        if !get_name_owner_call.set_destination("org.freedesktop.DBus")
            || !get_name_owner_call.set_path(&object_path)
        {
            let _ = options;
            return String::new();
        }
        let Some(request) = get_name_owner_call.raw_message() else {
            return String::new();
        };
        let Ok(result) =
            self.send_with_reply_and_block(request, ObjectProxy::<T>::TIMEOUT_USE_DEFAULT)
        else {
            return String::new();
        };
        let message: &Message<T> = &result;
        let mut reader = MessageReader::new(Some(message));
        let mut service_owner = String::new();
        if !reader.pop_string(&mut service_owner) {
            service_owner.clear();
        }
        service_owner
    }

    /// Gets the owner of a service name, and calls `callback` on the origin
    /// task runner with it.
    pub fn get_service_owner(
        self: &Rc<Self>,
        service_name: &str,
        callback: GetServiceOwnerCallback,
    ) {
        self.assert_on_origin_thread();
        let this = self.clone();
        let service_name = service_name.to_string();
        self.post_to_dbus(move || this.get_service_owner_internal(&service_name, callback));
    }

    fn get_service_owner_internal(&self, service_name: &str, callback: GetServiceOwnerCallback) {
        self.assert_on_dbus_thread();
        let mut service_owner = String::new();
        if self.connect() {
            service_owner = self
                .get_service_owner_and_block(service_name, GetServiceOwnerOption::SuppressErrors);
        }
        self.post_to_origin(move || callback(&service_owner));
    }

    /// Calls `callback` with the new owner each time the owner of `service_name` changes.
    pub fn listen_for_service_owner_change(
        self: &Rc<Self>,
        service_name: &str,
        callback: ServiceOwnerChangeCallback,
    ) {
        self.assert_on_origin_thread();
        debug_assert!(!service_name.is_empty());
        let this = self.clone();
        let service_name = service_name.to_string();
        self.post_to_dbus(move || {
            this.listen_for_service_owner_change_internal(&service_name, callback)
        });
    }

    fn listen_for_service_owner_change_internal(
        &self,
        service_name: &str,
        callback: ServiceOwnerChangeCallback,
    ) {
        self.assert_on_dbus_thread();
        if !self.connect() || !self.set_up_async_operations() {
            return;
        }
        if self.service_owner_changed_listener_map.borrow().is_empty() {
            self.add_filter_function(
                (FILTER_SERVICE_OWNER_CHANGED, self.self_addr()),
                self.make_filter(Self::on_service_owner_changed_filter),
            );
        }
        let listening = self
            .service_owner_changed_listener_map
            .borrow()
            .contains_key(service_name);
        if !listening {
            let rule = SERVICE_NAME_OWNER_CHANGE_MATCH_RULE.replace("{}", service_name);
            let mut error = Error::default();
            self.add_match(&rule, &mut error);
            if error.is_valid() {
                return;
            }
            self.service_owner_changed_listener_map
                .borrow_mut()
                .entry(service_name.to_string())
                .or_default()
                .push(callback);
            return;
        }
        let mut map = self.service_owner_changed_listener_map.borrow_mut();
        let Some(callbacks) = map.get_mut(service_name) else {
            return;
        };
        if callbacks
            .iter()
            .any(|existing| Rc::ptr_eq(existing, &callback))
        {
            return;
        }
        callbacks.push(callback);
    }

    /// Removes a callback that was added with [`Bus::listen_for_service_owner_change`].
    pub fn unlisten_for_service_owner_change(
        self: &Rc<Self>,
        service_name: &str,
        callback: ServiceOwnerChangeCallback,
    ) {
        self.assert_on_origin_thread();
        debug_assert!(!service_name.is_empty());
        let this = self.clone();
        let service_name = service_name.to_string();
        self.post_to_dbus(move || {
            this.unlisten_for_service_owner_change_internal(&service_name, callback)
        });
    }

    fn unlisten_for_service_owner_change_internal(
        &self,
        service_name: &str,
        callback: ServiceOwnerChangeCallback,
    ) {
        self.assert_on_dbus_thread();
        let now_empty = {
            let mut map = self.service_owner_changed_listener_map.borrow_mut();
            let Some(callbacks) = map.get_mut(service_name) else {
                return;
            };
            if let Some(position) = callbacks
                .iter()
                .position(|existing| Rc::ptr_eq(existing, &callback))
            {
                callbacks.remove(position);
            }
            callbacks.is_empty()
        };
        if !now_empty {
            return;
        }
        let rule = SERVICE_NAME_OWNER_CHANGE_MATCH_RULE.replace("{}", service_name);
        let mut error = Error::default();
        self.remove_match(&rule, &mut error);
        self.service_owner_changed_listener_map
            .borrow_mut()
            .remove(service_name);
        if self.service_owner_changed_listener_map.borrow().is_empty() {
            self.remove_filter_function((FILTER_SERVICE_OWNER_CHANGED, self.self_addr()));
        }
    }

    /// Returns the unique name of the connection, or an empty string.
    pub fn get_connection_name(&self) -> String {
        match self.conn() {
            Some(connection) => T::unique_name(&connection).unwrap_or_default(),
            None => String::new(),
        }
    }

    /// Returns true if the bus has a connection.
    pub fn is_connected(&self) -> bool {
        self.connection.borrow().is_some()
    }

    /// Returns true if the shutdown has been completed.
    pub fn shutdown_completed(&self) -> bool {
        self.shutdown_completed.get()
    }

    fn on_add_watch(&self, raw_watch: T::Watch) -> bool {
        self.assert_on_dbus_thread();
        let key = T::watch_key(&raw_watch);
        let mut watch = Watch::new(raw_watch);
        if watch.is_ready_to_be_watched() {
            watch.start_watching();
        }
        self.watches.borrow_mut().insert(key, watch);
        self.num_pending_watches
            .set(self.num_pending_watches.get() + 1);
        true
    }

    fn on_remove_watch(&self, raw_watch: T::Watch) {
        self.assert_on_dbus_thread();
        let removed = self.watches.borrow_mut().remove(&T::watch_key(&raw_watch));
        drop(removed);
        self.num_pending_watches
            .set(self.num_pending_watches.get() - 1);
    }

    fn on_toggle_watch(&self, raw_watch: T::Watch) {
        self.assert_on_dbus_thread();
        let mut watches = self.watches.borrow_mut();
        if let Some(watch) = watches.get_mut(&T::watch_key(&raw_watch)) {
            if watch.is_ready_to_be_watched() {
                watch.start_watching();
            } else {
                watch.stop_watching();
            }
        }
    }

    fn on_add_timeout(&self, raw_timeout: T::Timeout) -> bool {
        self.assert_on_dbus_thread();
        let key = T::timeout_key(&raw_timeout);
        let mut timeout = Timeout::new(raw_timeout);
        if timeout.is_ready_to_be_monitored() {
            timeout.start_monitoring(self);
        }
        self.timeouts.borrow_mut().insert(key, timeout);
        self.num_pending_timeouts
            .set(self.num_pending_timeouts.get() + 1);
        true
    }

    fn on_remove_timeout(&self, raw_timeout: T::Timeout) {
        self.assert_on_dbus_thread();
        let removed = self
            .timeouts
            .borrow_mut()
            .remove(&T::timeout_key(&raw_timeout));
        drop(removed);
        self.num_pending_timeouts
            .set(self.num_pending_timeouts.get() - 1);
    }

    fn on_toggle_timeout(&self, raw_timeout: T::Timeout) {
        self.assert_on_dbus_thread();
        let key = T::timeout_key(&raw_timeout);
        let mut timeouts = self.timeouts.borrow_mut();
        let Some(timeout) = timeouts.get_mut(&key) else {
            return;
        };
        if timeout.is_ready_to_be_monitored() {
            timeout.start_monitoring(self);
        } else {
            timeout.stop_monitoring();
        }
    }

    fn on_dispatch_status_changed(&self) {
        self.assert_on_dbus_thread();
        if let Some(this) = self.self_weak.upgrade() {
            self.post_to_dbus(move || this.process_all_incoming_data_if_any());
        }
    }

    fn on_connection_disconnected(&self) {
        self.assert_on_dbus_thread();
        // The C++ code aborts here when no callback was given. Logging is left
        // out, so the port does nothing in that case.
        let callback = self.on_disconnected.borrow_mut().take();
        if let Some(callback) = callback {
            self.post_to_origin(callback);
        }
    }

    fn on_service_owner_changed(&self, message: &T::Message) {
        self.assert_on_dbus_thread();
        let signal = Signal::<T>::from_raw_message(T::message_ref(message));
        if signal.get_member() != NAME_OWNER_CHANGED_SIGNAL
            || signal.get_interface() != DBUS_INTERFACE_DBUS
            || signal.get_sender() != DBUS_SERVICE_DBUS
        {
            return;
        }
        let signal_message: &Message<T> = &signal;
        let mut reader = MessageReader::new(Some(signal_message));
        let mut service_name = String::new();
        let mut old_owner = String::new();
        let mut new_owner = String::new();
        if !reader.pop_string(&mut service_name)
            || !reader.pop_string(&mut old_owner)
            || !reader.pop_string(&mut new_owner)
        {
            return;
        }
        let callbacks = match self
            .service_owner_changed_listener_map
            .borrow()
            .get(&service_name)
        {
            Some(callbacks) => callbacks.clone(),
            None => return,
        };
        for callback in callbacks {
            let owner = new_owner.clone();
            self.post_to_origin(move || callback(&owner));
        }
    }

    fn on_connection_disconnected_filter(&self, message: &T::Message) -> HandlerResult {
        if is_signal::<T>(message, DBUS_INTERFACE_LOCAL, DISCONNECTED_SIGNAL) {
            self.on_connection_disconnected();
        }
        HandlerResult::NotYetHandled
    }

    fn on_service_owner_changed_filter(&self, message: &T::Message) -> HandlerResult {
        if is_signal::<T>(message, DBUS_INTERFACE_DBUS, NAME_OWNER_CHANGED_SIGNAL) {
            self.on_service_owner_changed(message);
        }
        HandlerResult::NotYetHandled
    }

    /// Returns a filter that calls `filter` on the bus while the bus lives.
    fn make_filter(
        &self,
        filter: fn(&Self, &T::Message) -> HandlerResult,
    ) -> Rc<dyn Fn(&T::Message) -> HandlerResult> {
        let weak = self.self_weak.clone();
        Rc::new(move |message: &T::Message| match weak.upgrade() {
            Some(bus) => filter(&bus, message),
            None => HandlerResult::NotYetHandled,
        })
    }

    /// Returns the address of the bus, which tells its filters apart.
    fn self_addr(&self) -> usize {
        self as *const Self as usize
    }

    fn conn(&self) -> Option<Rc<T::Connection>> {
        self.connection.borrow().clone()
    }

    /// Runs `task` on the D-Bus task runner. Does nothing if there is none.
    pub(crate) fn post_to_dbus(&self, task: impl FnOnce() + 'static) {
        if let Some(queue) = self.get_dbus_task_runner() {
            queue.post(task);
        }
    }

    /// Runs `task` on the origin task runner. Does nothing if there is none.
    pub(crate) fn post_to_origin(&self, task: impl FnOnce() + 'static) {
        if let Some(queue) = &self.origin_task_runner {
            queue.post(task);
        }
    }
}

impl<T: Transport> Drop for Bus<T> {
    fn drop(&mut self) {
        debug_assert!(self.connection.borrow().is_none());
        debug_assert!(self.owned_service_names.borrow().is_empty());
        debug_assert!(self.match_rules_added.borrow().is_empty());
        debug_assert!(self.filter_functions_added.borrow().is_empty());
        debug_assert!(self.registered_object_paths.borrow().is_empty());
        debug_assert_eq!(self.num_pending_watches.get(), 0);
    }
}
