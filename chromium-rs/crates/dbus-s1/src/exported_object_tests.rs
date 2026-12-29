// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests for `exported_object.rs`, against an in-memory libdbus and bus.
//!
//! The C++ tests in `dbus/exported_object_unittest.cc` need a D-Bus daemon. These
//! tests run the same paths on a bus that keeps the messages in memory. The
//! bus runs on one thread, so its task runners are queues that the test
//! drains with [`FakeBus::pump`].

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use crate::error::Error;
use crate::exported_object::{
    ExportBus, ExportedObject, HandlerResult, MethodCallCallback, OnExportedCallback,
    ResponseSender, DBUS_ERROR_FAILED, DBUS_ERROR_UNKNOWN_METHOD,
};
use crate::libdbus::{
    Basic, FixedSlice, FixedVec, LibDbus, DBUS_MESSAGE_TYPE_ERROR, DBUS_MESSAGE_TYPE_METHOD_RETURN,
    DBUS_MESSAGE_TYPE_SIGNAL, DBUS_TYPE_INVALID, DBUS_TYPE_STRING,
};
use crate::message::{MethodCall, Response, Signal};
use crate::object_path::ObjectPath;

const OBJECT_PATH: &str = "/org/chromium/TestObject";
const INTERFACE: &str = "org.chromium.TestObject";

/// A message kept in memory. Handles to it are shared, as libdbus refs are.
#[derive(Debug, Default)]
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

/// An iterator over a message. Containers are not supported, so they report
/// `DBUS_TYPE_INVALID` and cannot be opened.
#[derive(Default)]
pub struct FakeIter {
    items: Vec<Basic>,
    pos: usize,
    target: Option<Msg>,
}

/// The libdbus calls, over [`FakeMessage`].
pub struct FakeLibDbus;

fn new_message(message_type: i32) -> Msg {
    Rc::new(RefCell::new(FakeMessage {
        message_type,
        ..FakeMessage::default()
    }))
}

impl LibDbus for FakeLibDbus {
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
        let error = new_message(DBUS_MESSAGE_TYPE_ERROR);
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

/// Returns the type code of the first argument, for checks of the reply.
fn first_argument_type(message: &Msg) -> i32 {
    FakeLibDbus::iter_arg_type(&FakeLibDbus::iter_init(message))
}

type Handlers = (Rc<dyn Fn(&Msg) -> HandlerResult>, Rc<dyn Fn()>);

#[derive(Default)]
struct BusState {
    connected: bool,
    registered: BTreeMap<String, Handlers>,
    sent: Vec<Msg>,
    dbus_tasks: VecDeque<Box<dyn FnOnce()>>,
    origin_tasks: VecDeque<Box<dyn FnOnce()>>,
}

/// An in-memory bus on one thread. Its task runners are queues.
pub struct FakeBus {
    state: RefCell<BusState>,
    has_dbus_thread: Cell<bool>,
    runs_on_dbus_sequence: Cell<bool>,
}

impl FakeBus {
    /// Makes a bus with a D-Bus thread, as the default bus has.
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            state: RefCell::new(BusState::default()),
            has_dbus_thread: Cell::new(true),
            runs_on_dbus_sequence: Cell::new(false),
        })
    }

    /// Makes the bus run its D-Bus tasks in the caller's sequence, as a
    /// bus does when the caller is on the D-Bus thread.
    pub fn set_runs_on_dbus_sequence(&self, runs: bool) {
        self.runs_on_dbus_sequence.set(runs);
    }

    /// Runs queued tasks until no task is left, on both task runners.
    pub fn pump(&self) {
        loop {
            // Take each task out before running it, since a task may post more.
            let next = self.state.borrow_mut().dbus_tasks.pop_front();
            if let Some(task) = next {
                task();
                continue;
            }
            let next = self.state.borrow_mut().origin_tasks.pop_front();
            match next {
                Some(task) => task(),
                None => return,
            }
        }
    }

    /// Delivers `message` to the handler registered for `path`, as libdbus
    /// does. Returns `NotYetHandled` if no handler is registered.
    pub fn dispatch(&self, path: &str, message: &Msg) -> HandlerResult {
        // Clone the handler out, so that it may call back into the bus.
        let handler = self
            .state
            .borrow()
            .registered
            .get(path)
            .map(|(on_message, _)| Rc::clone(on_message));
        match handler {
            Some(on_message) => on_message(message),
            None => HandlerResult::NotYetHandled,
        }
    }

    /// Returns the messages sent so far.
    pub fn sent(&self) -> Vec<Msg> {
        self.state.borrow().sent.clone()
    }

    /// Returns true if an object is registered at `path`.
    pub fn is_registered(&self, path: &str) -> bool {
        self.state.borrow().registered.contains_key(path)
    }

    /// Makes the bus disconnected, or connected again.
    pub fn set_connected(&self, connected: bool) {
        self.state.borrow_mut().connected = connected;
    }
}

impl ExportBus<FakeLibDbus> for FakeBus {
    // The bus runs on one thread, so both thread checks always pass.
    fn assert_on_dbus_thread(&self) {}
    fn assert_on_origin_thread(&self) {}
    fn has_dbus_thread(&self) -> bool {
        self.has_dbus_thread.get()
    }
    fn runs_tasks_in_current_sequence_on_dbus(&self) -> bool {
        self.runs_on_dbus_sequence.get()
    }
    fn connect(&self) -> bool {
        self.state.borrow_mut().connected = true;
        true
    }
    fn set_up_async_operations(&self) -> bool {
        true
    }
    fn is_connected(&self) -> bool {
        self.state.borrow().connected
    }
    fn try_register_object_path(
        &self,
        path: &ObjectPath,
        on_message: Rc<dyn Fn(&Msg) -> HandlerResult>,
        on_unregistered: Rc<dyn Fn()>,
    ) -> Result<(), Error> {
        let mut state = self.state.borrow_mut();
        if state.registered.contains_key(path.value()) {
            return Err(Error::new(
                "org.freedesktop.DBus.Error.ObjectPathInUse".to_string(),
                format!("{} is already registered", path.value()),
            ));
        }
        state
            .registered
            .insert(path.value().to_string(), (on_message, on_unregistered));
        Ok(())
    }
    fn unregister_object_path(&self, path: &ObjectPath) {
        let removed = self.state.borrow_mut().registered.remove(path.value());
        // libdbus calls the unregister function when it removes the path.
        if let Some((_, on_unregistered)) = removed {
            on_unregistered();
        }
    }
    fn send(&self, message: &Msg) -> bool {
        self.state.borrow_mut().sent.push(Rc::clone(message));
        true
    }
    fn message_ref(&self, message: &Msg) -> Msg {
        Rc::clone(message)
    }
    fn post_to_dbus_task_runner(&self, task: Box<dyn FnOnce()>) {
        self.state.borrow_mut().dbus_tasks.push_back(task);
    }
    fn post_to_origin_task_runner(&self, task: Box<dyn FnOnce()>) {
        self.state.borrow_mut().origin_tasks.push_back(task);
    }
}

/// Makes a method call message for the test object.
fn method_call(interface: &str, member: &str) -> MethodCall<FakeLibDbus> {
    let mut call = MethodCall::<FakeLibDbus>::new(interface, member);
    assert!(call.set_path(&ObjectPath::new(OBJECT_PATH)));
    assert!(call.set_sender(":1.42"));
    call.set_serial(7);
    call
}

/// Returns a callback that answers with an empty response and counts its runs.
fn answering_callback(runs: Rc<Cell<u32>>) -> MethodCallCallback<FakeLibDbus> {
    MethodCallCallback::new(move |_call, sender: ResponseSender<FakeLibDbus>| {
        runs.set(runs.get() + 1);
        sender(Some(Response::<FakeLibDbus>::create_empty()));
    })
}

/// Makes an exported object for the test path on `bus`.
fn make_object(bus: &Rc<FakeBus>) -> Rc<ExportedObject<FakeLibDbus, FakeBus>> {
    ExportedObject::new(Rc::clone(bus), &ObjectPath::new(OBJECT_PATH))
}

/// Exports a method on `object` with `callback`, and checks that it succeeded.
fn export(
    object: &Rc<ExportedObject<FakeLibDbus, FakeBus>>,
    member: &str,
    callback: MethodCallCallback<FakeLibDbus>,
) {
    assert!(object.export_method_and_block(INTERFACE, member, &callback));
}

#[test]
fn export_method_and_block_rejects_duplicates() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    let runs = Rc::new(Cell::new(0));
    assert!(object.export_method_and_block(INTERFACE, "Method", &answering_callback(runs.clone())));
    assert!(bus.is_registered(OBJECT_PATH));
    assert!(!object.export_method_and_block(INTERFACE, "Method", &answering_callback(runs)));
}

#[test]
fn unexport_method_and_block_requires_export() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    assert!(!object.unexport_method_and_block(INTERFACE, "Method"));
    export(&object, "Method", answering_callback(Rc::new(Cell::new(0))));
    assert!(object.unexport_method_and_block(INTERFACE, "Method"));
    assert!(!object.unexport_method_and_block(INTERFACE, "Method"));
}

#[test]
fn method_call_is_answered_with_response() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    let runs = Rc::new(Cell::new(0));
    export(&object, "Method", answering_callback(runs.clone()));

    let call = method_call(INTERFACE, "Method");
    let raw = call.raw_message().cloned().expect("raw");
    assert_eq!(bus.dispatch(OBJECT_PATH, &raw), HandlerResult::Handled);
    bus.pump();

    assert_eq!(runs.get(), 1);
    let sent = bus.sent();
    assert_eq!(sent.len(), 1);
    let reply = sent.first().expect("one reply");
    assert_eq!(
        FakeLibDbus::message_type(reply),
        DBUS_MESSAGE_TYPE_METHOD_RETURN
    );
    // The callback answers with `Response::create_empty()`, so the reply has no
    // reply serial, as the C++ response has none either.
    assert_eq!(FakeLibDbus::message_reply_serial(reply), 0);
}

#[test]
fn method_call_without_export_is_not_handled() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    export(&object, "Method", answering_callback(Rc::new(Cell::new(0))));

    let call = method_call(INTERFACE, "Unknown");
    let raw = call.raw_message().cloned().expect("raw");
    assert_eq!(
        bus.dispatch(OBJECT_PATH, &raw),
        HandlerResult::NotYetHandled
    );
    bus.pump();
    assert!(bus.sent().is_empty());
}

#[test]
fn method_call_without_interface_is_not_handled() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    export(&object, "Method", answering_callback(Rc::new(Cell::new(0))));

    let call = method_call("", "Method");
    let raw = call.raw_message().cloned().expect("raw");
    assert_eq!(
        bus.dispatch(OBJECT_PATH, &raw),
        HandlerResult::NotYetHandled
    );
}

#[test]
fn signals_are_not_handled_as_method_calls() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    export(&object, "Method", answering_callback(Rc::new(Cell::new(0))));

    let raw = FakeLibDbus::message_new(DBUS_MESSAGE_TYPE_SIGNAL).expect("message");
    assert_eq!(
        bus.dispatch(OBJECT_PATH, &raw),
        HandlerResult::NotYetHandled
    );
}

#[test]
fn method_call_for_short_lived_object_gets_error_response() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    // The callback is cancelled once `owner` is dropped, as a weak pointer is.
    let owner = Rc::new(());
    let weak_owner = Rc::downgrade(&owner);
    let runs = Rc::new(Cell::new(0));
    let runs_in_callback = Rc::clone(&runs);
    let callback = MethodCallCallback::with_cancellation(
        move |_call, _sender: ResponseSender<FakeLibDbus>| {
            runs_in_callback.set(runs_in_callback.get() + 1)
        },
        move || weak_owner.strong_count() == 0,
    );
    export(&object, "NeverRun", callback);
    drop(owner);

    let call = method_call(INTERFACE, "NeverRun");
    let raw = call.raw_message().cloned().expect("raw");
    assert_eq!(bus.dispatch(OBJECT_PATH, &raw), HandlerResult::Handled);
    bus.pump();

    assert_eq!(runs.get(), 0, "a cancelled callback must not run");
    let sent = bus.sent();
    assert_eq!(sent.len(), 1);
    let error = sent.first().expect("one reply");
    assert_eq!(FakeLibDbus::message_type(error), DBUS_MESSAGE_TYPE_ERROR);
    assert_eq!(
        FakeLibDbus::message_error_name(error).as_deref(),
        Some(DBUS_ERROR_UNKNOWN_METHOD)
    );
}

#[test]
fn failed_method_gets_failed_error_with_member() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    export(
        &object,
        "Broken",
        MethodCallCallback::new(|_call, sender: ResponseSender<FakeLibDbus>| sender(None)),
    );

    let call = method_call(INTERFACE, "Broken");
    let raw = call.raw_message().cloned().expect("raw");
    assert_eq!(bus.dispatch(OBJECT_PATH, &raw), HandlerResult::Handled);
    bus.pump();

    let sent = bus.sent();
    let error = sent.first().expect("one reply");
    assert_eq!(FakeLibDbus::message_type(error), DBUS_MESSAGE_TYPE_ERROR);
    assert_eq!(
        FakeLibDbus::message_error_name(error).as_deref(),
        Some(DBUS_ERROR_FAILED)
    );
    assert_eq!(
        FakeLibDbus::iter_get_basic(&FakeLibDbus::iter_init(error)),
        Some(Basic::String("error occurred in Broken".to_string()))
    );
    assert_eq!(first_argument_type(error), DBUS_TYPE_STRING);
}

#[test]
fn disconnected_bus_sends_no_reply() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    export(&object, "Method", answering_callback(Rc::new(Cell::new(0))));
    bus.set_connected(false);

    let call = method_call(INTERFACE, "Method");
    let raw = call.raw_message().cloned().expect("raw");
    assert_eq!(bus.dispatch(OBJECT_PATH, &raw), HandlerResult::Handled);
    bus.pump();
    assert!(bus.sent().is_empty());
}

#[test]
fn unregister_removes_the_object_path() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    export(&object, "Method", answering_callback(Rc::new(Cell::new(0))));
    assert!(bus.is_registered(OBJECT_PATH));

    object.unregister();
    assert!(!bus.is_registered(OBJECT_PATH));
    // A second unregister is a no-op.
    object.unregister();
}

#[test]
fn send_signal_sets_path_and_sends_synchronously() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    bus.set_runs_on_dbus_sequence(true);

    let mut signal = Signal::<FakeLibDbus>::new(INTERFACE, "Changed");
    object.send_signal(&mut signal);

    let sent = bus.sent();
    assert_eq!(sent.len(), 1);
    let message = sent.first().expect("one signal");
    assert_eq!(FakeLibDbus::message_type(message), DBUS_MESSAGE_TYPE_SIGNAL);
    assert_eq!(
        FakeLibDbus::message_path(message).as_deref(),
        Some(OBJECT_PATH)
    );
    assert_eq!(
        FakeLibDbus::message_member(message).as_deref(),
        Some("Changed")
    );
}

#[test]
fn send_signal_from_other_sequence_is_posted() {
    let bus = FakeBus::new();
    let object = make_object(&bus);

    let mut signal = Signal::<FakeLibDbus>::new(INTERFACE, "Changed");
    object.send_signal(&mut signal);
    // The signal waits for the D-Bus task runner.
    assert!(bus.sent().is_empty());
    bus.pump();
    assert_eq!(bus.sent().len(), 1);
}

#[test]
fn export_method_async_reports_success_to_origin() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    let reported = Rc::new(RefCell::new(Vec::<(String, String, bool)>::new()));
    let reported_in_callback = Rc::clone(&reported);
    let on_exported: OnExportedCallback = Box::new(move |interface, method, success| {
        reported_in_callback.borrow_mut().push((
            interface.to_string(),
            method.to_string(),
            success,
        ));
    });

    object.export_method(
        INTERFACE,
        "Method",
        answering_callback(Rc::new(Cell::new(0))),
        on_exported,
    );
    assert!(reported.borrow().is_empty(), "exporting is posted");
    bus.pump();
    assert_eq!(
        reported.borrow().as_slice(),
        [(INTERFACE.to_string(), "Method".to_string(), true)]
    );
    assert!(bus.is_registered(OBJECT_PATH));
}

#[test]
fn export_method_async_reports_failure_for_duplicate() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    export(&object, "Method", answering_callback(Rc::new(Cell::new(0))));

    let reported = Rc::new(Cell::new(None::<bool>));
    let reported_in_callback = Rc::clone(&reported);
    object.export_method(
        INTERFACE,
        "Method",
        answering_callback(Rc::new(Cell::new(0))),
        Box::new(move |_interface, _method, success| reported_in_callback.set(Some(success))),
    );
    bus.pump();
    assert_eq!(reported.get(), Some(false));
}

#[test]
fn unexport_method_async_reports_result() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    export(&object, "Method", answering_callback(Rc::new(Cell::new(0))));

    let reported = Rc::new(Cell::new(None::<bool>));
    let reported_in_callback = Rc::clone(&reported);
    object.unexport_method(
        INTERFACE,
        "Method",
        Box::new(move |_interface, _method, success| reported_in_callback.set(Some(success))),
    );
    bus.pump();
    assert_eq!(reported.get(), Some(true));

    // The method is gone, so a call is no longer handled.
    let call = method_call(INTERFACE, "Method");
    let raw = call.raw_message().cloned().expect("raw");
    assert_eq!(
        bus.dispatch(OBJECT_PATH, &raw),
        HandlerResult::NotYetHandled
    );
}

#[test]
fn handler_for_dropped_object_is_not_handled() {
    let bus = FakeBus::new();
    let object = make_object(&bus);
    export(&object, "Method", answering_callback(Rc::new(Cell::new(0))));
    drop(object);

    let call = method_call(INTERFACE, "Method");
    let raw = call.raw_message().cloned().expect("raw");
    assert_eq!(
        bus.dispatch(OBJECT_PATH, &raw),
        HandlerResult::NotYetHandled
    );
}

#[test]
fn dispatch_without_dbus_thread_runs_method_directly() {
    let bus = FakeBus::new();
    bus.has_dbus_thread.set(false);
    let object = make_object(&bus);
    let runs = Rc::new(Cell::new(0));
    export(&object, "Method", answering_callback(runs.clone()));

    let call = method_call(INTERFACE, "Method");
    let raw = call.raw_message().cloned().expect("raw");
    assert_eq!(bus.dispatch(OBJECT_PATH, &raw), HandlerResult::Handled);
    // Nothing is posted, so the reply is already sent.
    assert_eq!(runs.get(), 1);
    assert_eq!(bus.sent().len(), 1);
}
