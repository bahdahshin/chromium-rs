// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The connection-level libdbus calls that the bus and the object proxy make.
//!
//! `dbus_s1::libdbus::LibDbus` covers messages and iterators. This trait adds
//! connections, pending calls, filters, match rules, object paths and the
//! watch and timeout hooks that libdbus uses to drive its I/O. libdbus is a
//! third-party C library, so a port supplies the implementation of [`Transport`].
//!
//! Handles are opaque. A connection, pending call, watch or timeout is dropped
//! when its Rust value is dropped, which unrefs or frees it as the C calls do.
//! Errors that libdbus does not set are returned as [`Error::default()`].

use std::rc::Rc;

use dbus_s1::error::Error;
use dbus_s1::libdbus::LibDbus;
use dbus_s1::object_path::ObjectPath;

use crate::bus::Bus;

/// `DBUS_WATCH_READABLE`.
pub const DBUS_WATCH_READABLE: u32 = 1 << 0;
/// `DBUS_WATCH_WRITABLE`.
pub const DBUS_WATCH_WRITABLE: u32 = 1 << 1;

/// `DBUS_REQUEST_NAME_REPLY_PRIMARY_OWNER`.
pub const DBUS_REQUEST_NAME_REPLY_PRIMARY_OWNER: i32 = 1;
/// `DBUS_RELEASE_NAME_REPLY_RELEASED`.
pub const DBUS_RELEASE_NAME_REPLY_RELEASED: i32 = 1;
/// `DBUS_RELEASE_NAME_REPLY_NON_EXISTENT`.
pub const DBUS_RELEASE_NAME_REPLY_NON_EXISTENT: i32 = 2;

/// `DBUS_NAME_FLAG_ALLOW_REPLACEMENT`.
pub const DBUS_NAME_FLAG_ALLOW_REPLACEMENT: i32 = 1 << 0;
/// `DBUS_NAME_FLAG_REPLACE_EXISTING`.
pub const DBUS_NAME_FLAG_REPLACE_EXISTING: i32 = 1 << 1;
/// `DBUS_NAME_FLAG_DO_NOT_QUEUE`.
pub const DBUS_NAME_FLAG_DO_NOT_QUEUE: i32 = 1 << 2;

/// `DBUS_INTERFACE_DBUS`.
pub const DBUS_INTERFACE_DBUS: &str = "org.freedesktop.DBus";
/// `DBUS_INTERFACE_LOCAL`.
pub const DBUS_INTERFACE_LOCAL: &str = "org.freedesktop.DBus.Local";
/// `DBUS_SERVICE_DBUS`.
pub const DBUS_SERVICE_DBUS: &str = "org.freedesktop.DBus";

/// Which well-known bus libdbus connects to. Mirrors `DBusBusType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusKind {
    /// `DBUS_BUS_SESSION`.
    Session,
    /// `DBUS_BUS_SYSTEM`.
    System,
}

/// `DBusHandlerResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlerResult {
    /// `DBUS_HANDLER_RESULT_HANDLED`.
    Handled,
    /// `DBUS_HANDLER_RESULT_NOT_YET_HANDLED`.
    NotYetHandled,
}

/// Identifies a filter function and its user data, which is how libdbus
/// tells filters apart. The first value names the function, the second is the
/// address of the object the filter works on.
pub type FilterKey = (usize, usize);

/// Returns true if `message` is a signal with the given interface and member,
/// as `dbus_message_is_signal()` checks it.
pub fn is_signal<T: Transport>(message: &T::Message, interface: &str, member: &str) -> bool {
    T::message_type(message) == dbus_s1::libdbus::DBUS_MESSAGE_TYPE_SIGNAL
        && T::message_interface(message).as_deref() == Some(interface)
        && T::message_member(message).as_deref() == Some(member)
}

/// The functions of a registered object path, `DBusObjectPathVTable`, with
/// the user data held by the implementor.
pub trait ObjectPathVTable<T: Transport> {
    /// Called when the object path is unregistered.
    fn unregister_function(&self);
    /// Called for each message to the object path.
    fn message_function(&self, message: &T::Message) -> HandlerResult;
}

/// The callbacks that libdbus calls to watch file descriptors and timeouts,
/// and when the dispatch status changes. The bus implements this.
pub trait ConnectionHooks<T: Transport> {
    /// `DBusAddWatchFunction`. Returns false if memory is short.
    fn add_watch(&self, watch: T::Watch) -> bool;
    /// `DBusRemoveWatchFunction`.
    fn remove_watch(&self, watch: T::Watch);
    /// `DBusWatchToggledFunction`.
    fn toggle_watch(&self, watch: T::Watch);
    /// `DBusAddTimeoutFunction`. Returns false if memory is short.
    fn add_timeout(&self, timeout: T::Timeout) -> bool;
    /// `DBusRemoveTimeoutFunction`.
    fn remove_timeout(&self, timeout: T::Timeout);
    /// `DBusTimeoutToggledFunction`.
    fn toggle_timeout(&self, timeout: T::Timeout);
    /// `DBusDispatchStatusFunction`.
    fn dispatch_status_changed(&self);
}

/// The connection-level libdbus calls. The implementor is a marker type.
pub trait Transport: LibDbus + Sized + 'static
where
    Self::Message: 'static,
{
    /// A `DBusConnection`.
    type Connection: 'static;
    /// A `DBusPendingCall`.
    type PendingCall: 'static;
    /// A `DBusWatch`. Copies refer to the same watch.
    type Watch: Clone + 'static;
    /// A `DBusTimeout`. Copies refer to the same timeout.
    type Timeout: Clone + 'static;
    /// A file descriptor watch. Dropping it stops the watch, as dropping a
    /// `base::FileDescriptorWatcher::Controller` does.
    type FdWatch: 'static;

    /// `dbus_bus_get()` or `dbus_bus_get_private()`.
    fn bus_get(kind: BusKind, private: bool) -> Result<Self::Connection, Error>;
    /// `dbus_connection_open()` or `dbus_connection_open_private()`.
    fn connection_open(address: &str, private: bool) -> Result<Self::Connection, Error>;
    /// `dbus_bus_register()`.
    fn bus_register(connection: &Self::Connection) -> Result<(), Error>;
    /// `dbus_connection_set_exit_on_disconnect()`.
    fn set_exit_on_disconnect(connection: &Self::Connection, exit: bool);
    /// `dbus_connection_close()`.
    fn close(connection: &Self::Connection);
    /// `dbus_connection_add_filter()`. The filter is called for each message.
    fn add_filter(
        connection: &Self::Connection,
        key: FilterKey,
        filter: Rc<dyn Fn(&Self::Message) -> HandlerResult>,
    ) -> bool;
    /// `dbus_connection_remove_filter()`.
    fn remove_filter(connection: &Self::Connection, key: FilterKey);
    /// `dbus_bus_add_match()`.
    fn add_match(connection: &Self::Connection, rule: &str) -> Result<(), Error>;
    /// `dbus_bus_remove_match()`.
    fn remove_match(connection: &Self::Connection, rule: &str) -> Result<(), Error>;
    /// `dbus_bus_request_name()`. Returns the reply code.
    fn request_name(connection: &Self::Connection, name: &str, flags: i32) -> i32;
    /// `dbus_bus_release_name()`. Returns the reply code.
    fn release_name(connection: &Self::Connection, name: &str) -> i32;
    /// `dbus_connection_send_with_reply_and_block()`. The error is None if
    /// libdbus set none.
    fn send_with_reply_and_block(
        connection: &Self::Connection,
        request: &Self::Message,
        timeout_ms: i32,
    ) -> Result<Self::Message, Option<Error>>;
    /// `dbus_connection_send_with_reply()`. Returns the pending call, which is
    /// null if the connection is closed.
    fn send_with_reply(
        connection: &Self::Connection,
        request: &Self::Message,
        timeout_ms: i32,
    ) -> Option<Self::PendingCall>;
    /// `dbus_connection_send()`. Returns the serial of the message.
    fn send(connection: &Self::Connection, request: &Self::Message) -> Option<u32>;
    /// `dbus_message_ref()`. Returns another handle to the same message.
    fn message_ref(message: &Self::Message) -> Self::Message;
    /// `dbus_pending_call_set_notify()`. The implementation keeps the pending
    /// call alive until `notify` returns. Returns false if memory is short.
    fn pending_set_notify(
        pending: &Self::PendingCall,
        notify: Box<dyn FnOnce(&Self::PendingCall)>,
    ) -> bool;
    /// `dbus_pending_call_steal_reply()`.
    fn pending_steal_reply(pending: &Self::PendingCall) -> Option<Self::Message>;
    /// `dbus_pending_call_cancel()`.
    fn pending_cancel(pending: &Self::PendingCall);
    /// Returns a value that identifies the pending call while it lives.
    fn pending_key(pending: &Self::PendingCall) -> usize;
    /// `dbus_connection_set_watch_functions()`,
    /// `dbus_connection_set_timeout_functions()` and
    /// `dbus_connection_set_dispatch_status_function()`. The hooks are called
    /// from libdbus. Returns false if memory is short.
    fn set_connection_hooks(
        connection: &Self::Connection,
        hooks: Rc<dyn ConnectionHooks<Self>>,
    ) -> bool;
    /// `dbus_connection_try_register_object_path()` or, if `fallback`,
    /// `dbus_connection_try_register_fallback()`.
    fn try_register_object_path(
        connection: &Self::Connection,
        path: &str,
        vtable: Rc<dyn ObjectPathVTable<Self>>,
        fallback: bool,
    ) -> Result<(), Error>;
    /// `dbus_connection_unregister_object_path()`. Returns false if memory is
    /// short.
    fn unregister_object_path(connection: &Self::Connection, path: &str) -> bool;
    /// `dbus_bus_get_unique_name()`.
    fn unique_name(connection: &Self::Connection) -> Option<String>;
    /// Returns true if the dispatch status is `DBUS_DISPATCH_DATA_REMAINS`.
    fn dispatch_status_data_remains(connection: &Self::Connection) -> bool;
    /// `dbus_connection_dispatch()`. Returns true if data remains.
    fn dispatch(connection: &Self::Connection) -> bool;

    /// Returns a value that identifies the watch while it lives.
    fn watch_key(watch: &Self::Watch) -> usize;
    /// `dbus_watch_get_enabled()`.
    fn watch_enabled(watch: &Self::Watch) -> bool;
    /// `dbus_watch_get_flags()`.
    fn watch_flags(watch: &Self::Watch) -> u32;
    /// `dbus_watch_get_unix_fd()`.
    fn watch_unix_fd(watch: &Self::Watch) -> i32;
    /// `dbus_watch_handle()`. Returns false if memory is short.
    fn watch_handle(watch: &Self::Watch, flags: u32) -> bool;
    /// Watches a file descriptor for reading or for writing, and calls
    /// `on_ready` while it is ready. Drop the result to stop.
    fn watch_fd(fd: i32, writable: bool, on_ready: Rc<dyn Fn()>) -> Self::FdWatch;

    /// Returns a value that identifies the timeout while it lives.
    fn timeout_key(timeout: &Self::Timeout) -> usize;
    /// `dbus_timeout_get_enabled()`.
    fn timeout_enabled(timeout: &Self::Timeout) -> bool;
    /// `dbus_timeout_get_interval()`, in milliseconds.
    fn timeout_interval_ms(timeout: &Self::Timeout) -> i64;
    /// `dbus_timeout_handle()`. Returns false if memory is short.
    fn timeout_handle(timeout: &Self::Timeout) -> bool;

    /// Makes the object of an exported object at `path`, which is `new
    /// ExportedObject(bus, path)`. Exported objects are not in this crate.
    fn new_exported_object(bus: &Rc<Bus<Self>>, path: &ObjectPath) -> Rc<dyn ExportedObject>;
    /// Makes the object manager of `service` at `path`, which is
    /// `ObjectManager::Create(bus, service, path)`. Object managers are not in
    /// this crate.
    fn new_object_manager(
        bus: &Rc<Bus<Self>>,
        service: &str,
        path: &ObjectPath,
    ) -> Rc<dyn ObjectManager>;
}

/// The part of `dbus::ExportedObject` that the bus uses.
pub trait ExportedObject {
    /// `ExportedObject::Unregister()`.
    fn unregister(&self);
}

/// The part of `dbus::ObjectManager` that the bus uses.
pub trait ObjectManager {
    /// `ObjectManager::CleanUp()`.
    fn clean_up(&self);
}
