// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/dbus/common/blocking_method_caller.{h,cc}`.
//!
//! The C++ class posts the call to the D-Bus task runner and waits for it on
//! the calling thread. This port runs on one thread, so the call is made on the
//! proxy directly, and the result is the same.

use std::rc::Rc;

use dbus_s1::error::Error;
use dbus_s1::message::{MethodCall, Response};
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;

/// A utility to call D-Bus methods in a synchronous (blocking) way.
///
/// Blocking the thread until a call returns is not a good idea in most cases.
/// Avoid this class as much as you can.
pub struct BlockingMethodCaller<T: Transport> {
    /// The bus of the proxy. The C++ class keeps it for the D-Bus task runner.
    _bus: Rc<Bus<T>>,
    proxy: Rc<ObjectProxy<T>>,
}

impl<T: Transport> BlockingMethodCaller<T> {
    /// The constructor. The bus and the proxy must outlive the caller, which
    /// holds them here.
    pub fn new(bus: Rc<Bus<T>>, proxy: Rc<ObjectProxy<T>>) -> Self {
        Self { _bus: bus, proxy }
    }

    /// Calls the method and blocks until it returns. Gives the response, or the
    /// error that was returned or that happened while sending.
    pub fn call_method_and_block(
        &self,
        method_call: &mut MethodCall<T>,
    ) -> Result<Box<Response<T>>, Error> {
        self.proxy
            .call_method_and_block(method_call, ObjectProxy::<T>::TIMEOUT_USE_DEFAULT)
    }
}

#[cfg(test)]
mod tests {
    //! Port of `blocking_method_caller_unittest.cc`. The C++ test mocks the bus
    //! and the proxy with gmock. Here a transport keeps the messages in memory and
    //! answers `Echo` calls, so the real bus and proxy code runs.

    use std::cell::RefCell;
    use std::rc::Rc;

    use dbus_s1::error::Error;
    use dbus_s1::libdbus::{
        Basic, FixedSlice, FixedVec, LibDbus, DBUS_MESSAGE_TYPE_METHOD_RETURN, DBUS_TYPE_INVALID,
    };
    use dbus_s1::message::{MessageReader, MessageWriter, MethodCall};
    use dbus_s1::object_path::ObjectPath;
    use dbus_s2::bus::{Bus, BusType, ConnectionType, Options};
    use dbus_s2::transport::{
        BusKind, ConnectionHooks, ExportedObject, FilterKey, HandlerResult, ObjectManager,
        ObjectPathVTable, Transport,
    };

    use super::BlockingMethodCaller;

    /// A message kept in memory.
    #[derive(Default)]
    pub struct FakeMessage {
        message_type: i32,
        destination: Option<String>,
        path: Option<String>,
        interface: Option<String>,
        member: Option<String>,
        error_name: Option<String>,
        sender: Option<String>,
        signature: Option<String>,
        serial: u32,
        reply_serial: u32,
        auto_start: bool,
        args: Vec<Basic>,
    }

    type Msg = Rc<RefCell<FakeMessage>>;

    /// An iterator over the arguments of a message.
    #[derive(Default)]
    pub struct FakeIter {
        items: Vec<Basic>,
        pos: usize,
        target: Option<Msg>,
    }

    fn new_message(message_type: i32) -> Msg {
        Rc::new(RefCell::new(FakeMessage {
            message_type,
            ..FakeMessage::default()
        }))
    }

    impl LibDbus for EchoTransport {
        type Message = Msg;
        type Iter = FakeIter;

        fn version() -> (i32, i32, i32) {
            (1, 0, 0)
        }
        fn message_new(message_type: i32) -> Option<Msg> {
            Some(new_message(message_type))
        }
        fn message_new_method_return(call: &Msg) -> Option<Msg> {
            let call = call.borrow();
            let reply = new_message(DBUS_MESSAGE_TYPE_METHOD_RETURN);
            {
                let mut reply_mut = reply.borrow_mut();
                reply_mut.reply_serial = call.serial;
                reply_mut.destination = call.sender.clone();
            }
            Some(reply)
        }
        fn message_new_error(call: &Msg, name: &str, text: &str) -> Option<Msg> {
            let call = call.borrow();
            let error = new_message(dbus_s1::libdbus::DBUS_MESSAGE_TYPE_ERROR);
            {
                let mut error_mut = error.borrow_mut();
                error_mut.reply_serial = call.serial;
                error_mut.destination = call.sender.clone();
                error_mut.error_name = Some(name.to_string());
                error_mut.signature = Some("s".to_string());
                error_mut.args = vec![Basic::String(text.to_string())];
            }
            Some(error)
        }
        fn message_type(message: &Msg) -> i32 {
            message.borrow().message_type
        }
        fn message_destination(message: &Msg) -> Option<String> {
            message.borrow().destination.clone()
        }
        fn message_path(message: &Msg) -> Option<String> {
            message.borrow().path.clone()
        }
        fn message_interface(message: &Msg) -> Option<String> {
            message.borrow().interface.clone()
        }
        fn message_member(message: &Msg) -> Option<String> {
            message.borrow().member.clone()
        }
        fn message_error_name(message: &Msg) -> Option<String> {
            message.borrow().error_name.clone()
        }
        fn message_sender(message: &Msg) -> Option<String> {
            message.borrow().sender.clone()
        }
        fn message_signature(message: &Msg) -> Option<String> {
            message.borrow().signature.clone()
        }
        fn message_serial(message: &Msg) -> u32 {
            message.borrow().serial
        }
        fn message_reply_serial(message: &Msg) -> u32 {
            message.borrow().reply_serial
        }
        fn message_auto_start(message: &Msg) -> bool {
            message.borrow().auto_start
        }
        fn message_set_destination(message: &mut Msg, value: &str) -> bool {
            message.borrow_mut().destination = Some(value.to_string());
            true
        }
        fn message_set_path(message: &mut Msg, value: &str) -> bool {
            message.borrow_mut().path = Some(value.to_string());
            true
        }
        fn message_set_interface(message: &mut Msg, value: &str) -> bool {
            message.borrow_mut().interface = Some(value.to_string());
            true
        }
        fn message_set_member(message: &mut Msg, value: &str) -> bool {
            message.borrow_mut().member = Some(value.to_string());
            true
        }
        fn message_set_error_name(message: &mut Msg, value: &str) -> bool {
            message.borrow_mut().error_name = Some(value.to_string());
            true
        }
        fn message_set_sender(message: &mut Msg, value: &str) -> bool {
            message.borrow_mut().sender = Some(value.to_string());
            true
        }
        fn message_set_serial(message: &mut Msg, serial: u32) {
            message.borrow_mut().serial = serial;
        }
        fn message_set_reply_serial(message: &mut Msg, serial: u32) {
            message.borrow_mut().reply_serial = serial;
        }
        fn message_set_auto_start(message: &mut Msg, auto_start: bool) {
            message.borrow_mut().auto_start = auto_start;
        }
        fn validate_bus_name(value: &str) -> bool {
            !value.is_empty()
        }
        fn validate_interface(value: &str) -> bool {
            value.contains('.')
        }
        fn validate_member(value: &str) -> bool {
            !value.is_empty()
        }
        fn validate_error_name(value: &str) -> bool {
            value.contains('.')
        }
        fn validate_signature(_value: &str) -> bool {
            true
        }
        fn iter_init(message: &Msg) -> FakeIter {
            FakeIter {
                items: message.borrow().args.clone(),
                pos: 0,
                target: None,
            }
        }
        fn iter_init_append(message: &mut Msg) -> FakeIter {
            FakeIter {
                items: Vec::new(),
                pos: 0,
                target: Some(Rc::clone(message)),
            }
        }
        fn iter_arg_type(iter: &FakeIter) -> i32 {
            iter.items
                .get(iter.pos)
                .map_or(DBUS_TYPE_INVALID, Basic::dbus_type)
        }
        fn iter_get_basic(iter: &FakeIter) -> Option<Basic> {
            iter.items.get(iter.pos).cloned()
        }
        fn iter_next(iter: &mut FakeIter) -> bool {
            iter.pos += 1;
            iter.pos < iter.items.len()
        }
        fn iter_recurse(_iter: &FakeIter) -> FakeIter {
            FakeIter::default()
        }
        fn iter_signature(_iter: &FakeIter) -> Option<String> {
            None
        }
        fn iter_append_basic(iter: &mut FakeIter, value: &Basic) -> bool {
            match &iter.target {
                Some(target) => {
                    target.borrow_mut().args.push(value.clone());
                    true
                }
                None => false,
            }
        }
        fn iter_open_container(
            _iter: &mut FakeIter,
            _container_type: i32,
            _signature: Option<&str>,
        ) -> Option<FakeIter> {
            None
        }
        fn iter_close_container(_iter: &mut FakeIter, _sub: &mut FakeIter) -> bool {
            false
        }
        fn iter_append_fixed_array(_iter: &mut FakeIter, _values: FixedSlice) -> bool {
            false
        }
        fn iter_get_fixed_array(_iter: &FakeIter) -> Option<FixedVec> {
            None
        }
        fn close_fd(_fd: i32) {}
    }

    /// The transport of the test. Its connection is a unit value. The service
    /// answers `Echo` by returning the arguments of the call, and fails for any
    /// other method, as the C++ mock does. The libdbus calls are over
    /// [`FakeMessage`]; containers and fixed arrays are not used by `Echo`, so
    /// they report that they are not there.
    pub struct EchoTransport;

    impl Transport for EchoTransport {
        type Connection = ();
        type PendingCall = ();
        type Watch = usize;
        type Timeout = usize;
        type FdWatch = ();

        fn bus_get(_kind: BusKind, _private: bool) -> Result<(), Error> {
            Ok(())
        }
        fn connection_open(_address: &str, _private: bool) -> Result<(), Error> {
            Ok(())
        }
        fn bus_register(_connection: &()) -> Result<(), Error> {
            Ok(())
        }
        fn set_exit_on_disconnect(_connection: &(), _exit: bool) {}
        fn close(_connection: &()) {}
        fn add_filter(
            _connection: &(),
            _key: FilterKey,
            _filter: Rc<dyn Fn(&Msg) -> HandlerResult>,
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
            request: &Msg,
            _timeout_ms: i32,
        ) -> Result<Msg, Option<Error>> {
            let request = request.borrow();
            if request.interface.as_deref() != Some("org.chromium.TestInterface")
                || request.member.as_deref() != Some("Echo")
            {
                return Err(Some(Error::new(
                    "org.freedesktop.DBus.Error.UnknownMethod".to_string(),
                    "Unexpected method call".to_string(),
                )));
            }
            let reply = new_message(DBUS_MESSAGE_TYPE_METHOD_RETURN);
            {
                let mut reply_mut = reply.borrow_mut();
                reply_mut.args = request.args.clone();
                reply_mut.signature = Some("s".to_string());
            }
            Ok(reply)
        }
        fn send_with_reply(_connection: &(), _request: &Msg, _timeout_ms: i32) -> Option<()> {
            None
        }
        fn send(_connection: &(), _request: &Msg) -> Option<u32> {
            None
        }
        fn message_ref(message: &Msg) -> Msg {
            Rc::clone(message)
        }
        fn pending_set_notify(_pending: &(), _notify: Box<dyn FnOnce(&())>) -> bool {
            true
        }
        fn pending_steal_reply(_pending: &()) -> Option<Msg> {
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

    struct NoExportedObject;

    impl ExportedObject for NoExportedObject {
        fn unregister(&self) {}
    }

    struct NoObjectManager;

    impl ObjectManager for NoObjectManager {
        fn clean_up(&self) {}
    }

    #[test]
    fn echo() {
        const HELLO: &str = "Hello";
        let bus: Rc<Bus<EchoTransport>> = Bus::new(Options {
            bus_type: BusType::CustomAddress,
            connection_type: ConnectionType::Private,
            address: "unix:path=/nonexistent".to_string(),
            ..Options::default()
        });
        // Get an object proxy from the bus, for the same service and path as the C++ test.
        let proxy = bus.get_object_proxy(
            "org.chromium.TestService",
            &ObjectPath::new("/org/chromium/TestObject"),
        );

        // Create a method call.
        let mut method_call =
            MethodCall::<EchoTransport>::new("org.chromium.TestInterface", "Echo");
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_string(HELLO);
        }

        // Call the method.
        let caller = BlockingMethodCaller::new(bus.clone(), proxy);
        let result = caller.call_method_and_block(&mut method_call);
        let Ok(response) = result else {
            panic!("the call did not return a response");
        };

        // The text message is echoed back.
        let mut reader = MessageReader::new(Some(&*response));
        let mut text_message = String::new();
        assert!(reader.pop_string(&mut text_message));
        assert_eq!(text_message, HELLO);
        drop(response);
        bus.shutdown_and_block();
    }
}
