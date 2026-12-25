// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the bus unit tests that need no D-Bus connection. The transport
//! here has no connection, so every libdbus call fails or does nothing.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use dbus_s1::error::Error;
use dbus_s1::libdbus::{Basic, FixedSlice, FixedVec, LibDbus};
use dbus_s1::object_path::ObjectPath;

use crate::bus::{Bus, Options, Timeout};
use crate::object_proxy::ObjectProxy;
use crate::transport::{
    BusKind, ConnectionHooks, ExportedObject, FilterKey, HandlerResult, ObjectManager,
    ObjectPathVTable, Transport,
};

thread_local! {
    /// How many times libdbus was asked to handle a timeout.
    static HANDLED_TIMEOUTS: Cell<u32> = const { Cell::new(0) };
}

/// A libdbus that has no messages and no connections.
struct NoConnection;

struct NoExportedObject;

impl ExportedObject for NoExportedObject {
    fn unregister(&self) {}
}

struct NoObjectManager;

impl ObjectManager for NoObjectManager {
    fn clean_up(&self) {}
}

impl LibDbus for NoConnection {
    type Message = ();
    type Iter = ();

    fn version() -> (i32, i32, i32) {
        (0, 0, 0)
    }
    fn message_new(_message_type: i32) -> Option<()> {
        None
    }
    fn message_new_method_return(_call: &()) -> Option<()> {
        None
    }
    fn message_new_error(_call: &(), _name: &str, _text: &str) -> Option<()> {
        None
    }
    fn message_type(_message: &()) -> i32 {
        0
    }
    fn message_destination(_message: &()) -> Option<String> {
        None
    }
    fn message_path(_message: &()) -> Option<String> {
        None
    }
    fn message_interface(_message: &()) -> Option<String> {
        None
    }
    fn message_member(_message: &()) -> Option<String> {
        None
    }
    fn message_error_name(_message: &()) -> Option<String> {
        None
    }
    fn message_sender(_message: &()) -> Option<String> {
        None
    }
    fn message_signature(_message: &()) -> Option<String> {
        None
    }
    fn message_serial(_message: &()) -> u32 {
        0
    }
    fn message_reply_serial(_message: &()) -> u32 {
        0
    }
    fn message_auto_start(_message: &()) -> bool {
        false
    }
    fn message_set_destination(_message: &mut (), _value: &str) -> bool {
        false
    }
    fn message_set_path(_message: &mut (), _value: &str) -> bool {
        false
    }
    fn message_set_interface(_message: &mut (), _value: &str) -> bool {
        false
    }
    fn message_set_member(_message: &mut (), _value: &str) -> bool {
        false
    }
    fn message_set_error_name(_message: &mut (), _value: &str) -> bool {
        false
    }
    fn message_set_sender(_message: &mut (), _value: &str) -> bool {
        false
    }
    fn message_set_serial(_message: &mut (), _serial: u32) {}
    fn message_set_reply_serial(_message: &mut (), _serial: u32) {}
    fn message_set_auto_start(_message: &mut (), _auto_start: bool) {}
    fn validate_bus_name(_value: &str) -> bool {
        false
    }
    fn validate_interface(_value: &str) -> bool {
        false
    }
    fn validate_member(_value: &str) -> bool {
        false
    }
    fn validate_error_name(_value: &str) -> bool {
        false
    }
    fn validate_signature(_value: &str) -> bool {
        false
    }
    fn iter_init(_message: &()) {}
    fn iter_init_append(_message: &mut ()) {}
    fn iter_arg_type(_iter: &()) -> i32 {
        0
    }
    fn iter_get_basic(_iter: &()) -> Option<Basic> {
        None
    }
    fn iter_next(_iter: &mut ()) -> bool {
        false
    }
    fn iter_recurse(_iter: &()) {}
    fn iter_signature(_iter: &()) -> Option<String> {
        None
    }
    fn iter_append_basic(_iter: &mut (), _value: &Basic) -> bool {
        false
    }
    fn iter_open_container(
        _iter: &mut (),
        _container_type: i32,
        _signature: Option<&str>,
    ) -> Option<()> {
        None
    }
    fn iter_close_container(_iter: &mut (), _sub: &mut ()) -> bool {
        false
    }
    fn iter_append_fixed_array(_iter: &mut (), _values: FixedSlice) -> bool {
        false
    }
    fn iter_get_fixed_array(_iter: &()) -> Option<FixedVec> {
        None
    }
    fn close_fd(_fd: i32) {}
}

impl Transport for NoConnection {
    type Connection = ();
    type PendingCall = ();
    type Watch = usize;
    type Timeout = usize;
    type FdWatch = ();

    fn bus_get(_kind: BusKind, _private: bool) -> Result<(), Error> {
        Err(Error::default())
    }
    fn connection_open(_address: &str, _private: bool) -> Result<(), Error> {
        Err(Error::default())
    }
    fn bus_register(_connection: &()) -> Result<(), Error> {
        Err(Error::default())
    }
    fn set_exit_on_disconnect(_connection: &(), _exit: bool) {}
    fn close(_connection: &()) {}
    fn add_filter(
        _connection: &(),
        _key: FilterKey,
        _filter: Rc<dyn Fn(&()) -> HandlerResult>,
    ) -> bool {
        true
    }
    fn remove_filter(_connection: &(), _key: FilterKey) {}
    fn add_match(_connection: &(), _rule: &str) -> Result<(), Error> {
        Ok(())
    }
    fn remove_match(_connection: &(), _rule: &str) -> Result<(), Error> {
        Ok(())
    }
    fn request_name(_connection: &(), _name: &str, _flags: i32) -> i32 {
        0
    }
    fn release_name(_connection: &(), _name: &str) -> i32 {
        0
    }
    fn send_with_reply_and_block(
        _connection: &(),
        _request: &(),
        _timeout_ms: i32,
    ) -> Result<(), Option<Error>> {
        Err(None)
    }
    fn send_with_reply(_connection: &(), _request: &(), _timeout_ms: i32) -> Option<()> {
        None
    }
    fn send(_connection: &(), _request: &()) -> Option<u32> {
        None
    }
    fn message_ref(_message: &()) {}
    fn pending_set_notify(_pending: &(), _notify: Box<dyn FnOnce(&())>) -> bool {
        true
    }
    fn pending_steal_reply(_pending: &()) -> Option<()> {
        None
    }
    fn pending_cancel(_pending: &()) {}
    fn pending_key(_pending: &()) -> usize {
        0
    }
    fn set_connection_hooks(_connection: &(), _hooks: Rc<dyn ConnectionHooks<Self>>) -> bool {
        true
    }
    fn try_register_object_path(
        _connection: &(),
        _path: &str,
        _vtable: Rc<dyn ObjectPathVTable<Self>>,
        _fallback: bool,
    ) -> Result<(), Error> {
        Ok(())
    }
    fn unregister_object_path(_connection: &(), _path: &str) -> bool {
        true
    }
    fn unique_name(_connection: &()) -> Option<String> {
        None
    }
    fn dispatch_status_data_remains(_connection: &()) -> bool {
        false
    }
    fn dispatch(_connection: &()) -> bool {
        false
    }
    fn watch_key(watch: &usize) -> usize {
        *watch
    }
    fn watch_enabled(_watch: &usize) -> bool {
        true
    }
    fn watch_flags(_watch: &usize) -> u32 {
        0
    }
    fn watch_unix_fd(_watch: &usize) -> i32 {
        -1
    }
    fn watch_handle(_watch: &usize, _flags: u32) -> bool {
        true
    }
    fn watch_fd(_fd: i32, _writable: bool, _on_ready: Rc<dyn Fn()>) {}
    fn timeout_key(timeout: &usize) -> usize {
        *timeout
    }
    fn timeout_enabled(_timeout: &usize) -> bool {
        true
    }
    fn timeout_interval_ms(_timeout: &usize) -> i64 {
        0
    }
    fn timeout_handle(_timeout: &usize) -> bool {
        HANDLED_TIMEOUTS.with(|count| count.set(count.get() + 1));
        true
    }
    fn new_exported_object(_bus: &Rc<Bus<Self>>, _path: &ObjectPath) -> Rc<dyn ExportedObject> {
        Rc::new(NoExportedObject)
    }
    fn new_object_manager(
        _bus: &Rc<Bus<Self>>,
        _service: &str,
        _path: &ObjectPath,
    ) -> Rc<dyn ObjectManager> {
        Rc::new(NoObjectManager)
    }
}

#[test]
fn get_object_proxy() {
    let bus = Bus::<NoConnection>::new(Options::default());
    let test_object = ObjectPath::new("/org/chromium/TestObject");
    let object_proxy1 = bus.get_object_proxy("org.chromium.TestService", &test_object);
    // This should return the same object.
    let object_proxy2 = bus.get_object_proxy("org.chromium.TestService", &test_object);
    assert!(Rc::ptr_eq(&object_proxy1, &object_proxy2));
    // This should not.
    let object_proxy3 = bus.get_object_proxy(
        "org.chromium.TestService",
        &ObjectPath::new("/org/chromium/DifferentTestObject"),
    );
    assert!(!Rc::ptr_eq(&object_proxy1, &object_proxy3));
    drop((object_proxy1, object_proxy2, object_proxy3));
    bus.shutdown_and_block();
}

#[test]
fn get_object_proxy_ignore_unknown_service() {
    let bus = Bus::<NoConnection>::new(Options::default());
    let test_object = ObjectPath::new("/org/chromium/TestObject");
    let options = ObjectProxy::<NoConnection>::IGNORE_SERVICE_UNKNOWN_ERRORS;
    let object_proxy1 =
        bus.get_object_proxy_with_options("org.chromium.TestService", &test_object, options);
    // This should return the same object.
    let object_proxy2 =
        bus.get_object_proxy_with_options("org.chromium.TestService", &test_object, options);
    assert!(Rc::ptr_eq(&object_proxy1, &object_proxy2));
    // This should not.
    let object_proxy3 = bus.get_object_proxy_with_options(
        "org.chromium.TestService",
        &ObjectPath::new("/org/chromium/DifferentTestObject"),
        options,
    );
    assert!(!Rc::ptr_eq(&object_proxy1, &object_proxy3));
    drop((object_proxy1, object_proxy2, object_proxy3));
    bus.shutdown_and_block();
}

#[test]
fn get_exported_object() {
    let bus = Bus::<NoConnection>::new(Options::default());
    let test_object = ObjectPath::new("/org/chromium/TestObject");
    let exported1 = bus.get_exported_object(&test_object);
    // This should return the same object.
    let exported2 = bus.get_exported_object(&test_object);
    assert!(Rc::ptr_eq(&exported1, &exported2));
    // This should not.
    let exported3 = bus.get_exported_object(&ObjectPath::new("/org/chromium/DifferentTestObject"));
    assert!(!Rc::ptr_eq(&exported1, &exported3));
    drop((exported1, exported2, exported3));
    bus.shutdown_and_block();
}

#[test]
fn shutdown_and_block() {
    let bus = Bus::<NoConnection>::new(Options::default());
    assert!(!bus.shutdown_completed());
    // Shut down synchronously.
    bus.shutdown_and_block();
    assert!(bus.shutdown_completed());
}

#[test]
fn stop_monitoring_cancels_every_pending_check() {
    HANDLED_TIMEOUTS.with(|count| count.set(0));
    let queue = TaskQueue::default();
    let bus = Bus::<NoConnection>::new(Options {
        dbus_task_runner: Some(queue.clone()),
        ..Options::default()
    });
    let mut timeout = Timeout::<NoConnection>::new(1);
    // Two starts without a stop post two checks, and one stop cancels both,
    // as the weak pointers of the C++ timeout do.
    timeout.start_monitoring(&bus);
    timeout.start_monitoring(&bus);
    timeout.stop_monitoring();
    queue.run_until_idle();
    assert_eq!(HANDLED_TIMEOUTS.with(Cell::get), 0);
    // A start after the stop posts a check that runs.
    timeout.start_monitoring(&bus);
    queue.run_until_idle();
    assert_eq!(HANDLED_TIMEOUTS.with(Cell::get), 1);
    drop(timeout);
    bus.shutdown_and_block();
}
