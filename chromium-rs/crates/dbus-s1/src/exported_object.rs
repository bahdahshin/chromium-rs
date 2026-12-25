// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/exported_object.h` and `dbus/exported_object.cc`.
//!
//! An [`ExportedObject`] serves method calls for one object path. The bus
//! calls that it makes are in [`ExportBus`], which the caller implements. The
//! task runners of the C++ code are the `post_to_*` methods of that trait.
//!
//! The object is always shared through an `Rc`, as the C++ object is reference
//! counted. The callbacks that libdbus calls hold it weakly.

#![allow(clippy::type_complexity)]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use crate::error::Error;
use crate::libdbus::LibDbus;
use crate::message::{ErrorResponse, MethodCall, Response, Signal};
use crate::object_path::ObjectPath;

/// `DBUS_ERROR_FAILED`.
pub const DBUS_ERROR_FAILED: &str = "org.freedesktop.DBus.Error.Failed";
/// `DBUS_ERROR_UNKNOWN_METHOD`.
pub const DBUS_ERROR_UNKNOWN_METHOD: &str = "org.freedesktop.DBus.Error.UnknownMethod";

/// `DBusHandlerResult`, the answer of a message handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlerResult {
    /// `DBUS_HANDLER_RESULT_HANDLED`.
    Handled,
    /// `DBUS_HANDLER_RESULT_NOT_YET_HANDLED`.
    NotYetHandled,
}

/// Called to send a response from an exported method. `None` means that an
/// error prevented the response, as the C++ `nullptr` does.
///
/// `ExportedObject::ResponseSender` in C++.
pub type ResponseSender<L> = Box<dyn FnOnce(Option<Box<Response<L>>>)>;

/// Called when method exporting or unexporting is done. Arguments are the
/// interface name, the method name and whether the call succeeded.
///
/// `ExportedObject::OnExportedCallback` and `OnUnexportedCallback` in C++.
pub type OnExportedCallback = Box<dyn FnOnce(&str, &str, bool)>;

/// The callback that runs an exported method, as
/// `ExportedObject::MethodCallCallback` in C++.
///
/// The method call is passed as a shared reference, because the response
/// sender keeps the call alive too. The C++ callback gets a non-const pointer.
pub struct MethodCallCallback<L: LibDbus + 'static> {
    run: Rc<dyn Fn(&MethodCall<L>, ResponseSender<L>)>,
    is_cancelled: Rc<dyn Fn() -> bool>,
}

impl<L: LibDbus + 'static> MethodCallCallback<L> {
    /// Makes a callback that is never cancelled.
    pub fn new(run: impl Fn(&MethodCall<L>, ResponseSender<L>) + 'static) -> Self {
        Self::with_cancellation(run, || false)
    }

    /// Makes a callback that reports `is_cancelled` as its cancellation state,
    /// as `base::RepeatingCallback` does when its weak pointer is gone.
    pub fn with_cancellation(
        run: impl Fn(&MethodCall<L>, ResponseSender<L>) + 'static,
        is_cancelled: impl Fn() -> bool + 'static,
    ) -> Self {
        Self {
            run: Rc::new(run),
            is_cancelled: Rc::new(is_cancelled),
        }
    }

    /// Returns true if the callback was cancelled. `IsCancelled()` in C++.
    pub fn is_cancelled(&self) -> bool {
        (self.is_cancelled)()
    }

    /// Runs the callback. `Run()` in C++.
    pub fn run(&self, method_call: &MethodCall<L>, response_sender: ResponseSender<L>) {
        (self.run)(method_call, response_sender)
    }
}

impl<L: LibDbus + 'static> Clone for MethodCallCallback<L> {
    fn clone(&self) -> Self {
        Self {
            run: Rc::clone(&self.run),
            is_cancelled: Rc::clone(&self.is_cancelled),
        }
    }
}

/// The bus calls that an [`ExportedObject`] makes. `dbus::Bus` in C++.
///
/// The thread checks of the C++ bus are the two `assert_on_*` methods. The
/// task runners are the two `post_to_*` methods.
pub trait ExportBus<L: LibDbus> {
    /// `Bus::AssertOnDBusThread()`.
    fn assert_on_dbus_thread(&self);
    /// `Bus::AssertOnOriginThread()`.
    fn assert_on_origin_thread(&self);
    /// `Bus::HasDBusThread()`.
    fn has_dbus_thread(&self) -> bool;
    /// `Bus::GetDBusTaskRunner()->RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence_on_dbus(&self) -> bool;
    /// `Bus::Connect()`. Blocks until the bus is connected.
    fn connect(&self) -> bool;
    /// `Bus::SetUpAsyncOperations()`.
    fn set_up_async_operations(&self) -> bool;
    /// `Bus::IsConnected()`.
    fn is_connected(&self) -> bool;
    /// `Bus::TryRegisterObjectPath()`. `on_message` handles each message to
    /// the path, and `on_unregistered` runs when libdbus unregisters it.
    fn try_register_object_path(
        &self,
        path: &ObjectPath,
        on_message: Rc<dyn Fn(&L::Message) -> HandlerResult>,
        on_unregistered: Rc<dyn Fn()>,
    ) -> Result<(), Error>;
    /// `Bus::UnregisterObjectPath()`.
    fn unregister_object_path(&self, path: &ObjectPath);
    /// `Bus::Send()`. Returns false if the message could not be sent.
    fn send(&self, message: &L::Message) -> bool;
    /// `dbus_message_ref()`. Returns another handle to the same message.
    fn message_ref(&self, message: &L::Message) -> L::Message;
    /// Posts `task` to the D-Bus task runner.
    fn post_to_dbus_task_runner(&self, task: Box<dyn FnOnce()>);
    /// Posts `task` to the origin task runner.
    fn post_to_origin_task_runner(&self, task: Box<dyn FnOnce()>);
}

/// Stops the process, after writing `message`. Stands in for `LOG(FATAL)` and
/// for a failed `CHECK`, which abort in C++.
fn fatal(message: &str) -> ! {
    eprintln!("{message}");
    std::process::abort()
}

/// Returns `interface.member`, as `dbus::GetAbsoluteMemberName()` does.
fn get_absolute_member_name(interface: &str, member: &str) -> String {
    format!("{interface}.{member}")
}

/// Ensures that the wrapped [`ResponseSender`] is invoked. Dropping it
/// without a response is fatal, as the C++ destructor's `LOG(FATAL)` is.
struct ResponseSenderWrapper<L: LibDbus + 'static> {
    interface: String,
    member: String,
    sender: Option<ResponseSender<L>>,
}

impl<L: LibDbus + 'static> ResponseSenderWrapper<L> {
    fn new(interface: String, member: String, sender: ResponseSender<L>) -> Self {
        Self {
            interface,
            member,
            sender: Some(sender),
        }
    }

    /// Returns a sender that runs `sender` through a wrapper. `Create()` in C++.
    fn create(interface: String, member: String, sender: ResponseSender<L>) -> ResponseSender<L> {
        let wrapper = Self::new(interface, member, sender);
        Box::new(move |response| wrapper.run_sender(response))
    }

    /// Runs the wrapped sender. `RunSender()` in C++.
    fn run_sender(mut self, response: Option<Box<Response<L>>>) {
        match self.sender.take() {
            Some(sender) => sender(response),
            // CHECK(sender_) in C++.
            None => fatal(&format!(
                "ResponseSender did not run for {}.{}",
                self.interface, self.member
            )),
        }
    }
}

impl<L: LibDbus + 'static> Drop for ResponseSenderWrapper<L> {
    fn drop(&mut self) {
        // `sender_` must have run (or not be set).
        if self.sender.is_some() {
            fatal(&format!(
                "ResponseSender did not run for {}.{}",
                self.interface, self.member
            ));
        }
    }
}

/// Exports objects and methods to other D-Bus clients. `dbus::ExportedObject`
/// in C++.
pub struct ExportedObject<L: LibDbus + 'static, B: ExportBus<L> + 'static> {
    bus: Rc<B>,
    object_path: ObjectPath,
    object_is_registered: Cell<bool>,
    // Keys are absolute method names (interface name and method name).
    method_table: RefCell<BTreeMap<String, MethodCallCallback<L>>>,
}

impl<L: LibDbus + 'static, B: ExportBus<L> + 'static> ExportedObject<L, B> {
    /// Makes an exported object for `object_path`. Client code should use the
    /// bus to make one, as `Bus::GetExportedObject()` does in C++. Aborts if
    /// the path is not valid, as `LOG(FATAL)` does.
    pub fn new(bus: Rc<B>, object_path: &ObjectPath) -> Rc<Self> {
        if !object_path.is_valid() {
            fatal(object_path.value());
        }
        Rc::new(Self {
            bus,
            object_path: object_path.clone(),
            object_is_registered: Cell::new(false),
            method_table: RefCell::new(BTreeMap::new()),
        })
    }

    /// Exports the method, and blocks until exporting is done. Returns true on
    /// success. `BLOCKING CALL`.
    ///
    /// `method_call_callback` runs on the origin thread when the method is
    /// called. Export all methods before the bus requests a service name, or
    /// clients may call a method that is not yet exported.
    pub fn export_method_and_block(
        self: &Rc<Self>,
        interface_name: &str,
        method_name: &str,
        method_call_callback: &MethodCallCallback<L>,
    ) -> bool {
        self.bus.assert_on_dbus_thread();

        // Check if the method is already exported.
        let absolute_method_name = get_absolute_member_name(interface_name, method_name);
        if self
            .method_table
            .borrow()
            .contains_key(&absolute_method_name)
        {
            return false;
        }

        if !self.bus.connect() {
            return false;
        }
        if !self.bus.set_up_async_operations() {
            return false;
        }
        if !self.register() {
            return false;
        }

        // Add the method callback to the method table.
        self.method_table
            .borrow_mut()
            .insert(absolute_method_name, method_call_callback.clone());
        true
    }

    /// Unexports the method, and blocks until unexporting is done. Returns
    /// true on success. `BLOCKING CALL`.
    pub fn unexport_method_and_block(&self, interface_name: &str, method_name: &str) -> bool {
        self.bus.assert_on_dbus_thread();

        let absolute_method_name = get_absolute_member_name(interface_name, method_name);
        self.method_table
            .borrow_mut()
            .remove(&absolute_method_name)
            .is_some()
    }

    /// Requests to export the method. `on_exported_callback` runs on the origin
    /// thread when exporting succeeds or fails. Must be called on the origin
    /// thread.
    pub fn export_method(
        self: &Rc<Self>,
        interface_name: &str,
        method_name: &str,
        method_call_callback: MethodCallCallback<L>,
        on_exported_callback: OnExportedCallback,
    ) {
        self.bus.assert_on_origin_thread();

        let this = Rc::clone(self);
        let interface_name = interface_name.to_string();
        let method_name = method_name.to_string();
        self.bus.post_to_dbus_task_runner(Box::new(move || {
            this.export_method_internal(
                interface_name,
                method_name,
                method_call_callback,
                on_exported_callback,
            )
        }));
    }

    /// Requests to unexport the method. `on_unexported_callback` runs on the
    /// origin thread. Must be called on the origin thread.
    pub fn unexport_method(
        self: &Rc<Self>,
        interface_name: &str,
        method_name: &str,
        on_unexported_callback: OnExportedCallback,
    ) {
        self.bus.assert_on_origin_thread();

        let this = Rc::clone(self);
        let interface_name = interface_name.to_string();
        let method_name = method_name.to_string();
        self.bus.post_to_dbus_task_runner(Box::new(move || {
            this.unexport_method_internal(interface_name, method_name, on_unexported_callback)
        }));
    }

    /// Sends the signal from this object. It is sent synchronously on the D-Bus
    /// thread and asynchronously from any other thread.
    ///
    /// The signal's path is set to this object's path. The signal is not kept
    /// after the call, and a reference to its message is sent instead.
    pub fn send_signal(self: &Rc<Self>, signal: &mut Signal<L>) {
        // For signals, the object path is the path to the sender object.
        if !signal.set_path(&self.object_path) {
            fatal("SetPath failed for a signal"); // CHECK(signal->SetPath(...)).
        }

        // Keep a reference to the message until it is sent, as the C++ code
        // does with dbus_message_ref().
        let Some(raw) = signal.raw_message() else {
            return;
        };
        let signal_message = self.bus.message_ref(raw);

        if self.bus.runs_tasks_in_current_sequence_on_dbus() {
            self.send_signal_internal(signal_message);
        } else {
            let this = Rc::clone(self);
            self.bus.post_to_dbus_task_runner(Box::new(move || {
                this.send_signal_internal(signal_message)
            }));
        }
    }

    /// Unregisters the object from the bus. Blocks. The bus unregisters
    /// objects itself, so client code does not need to. `BLOCKING CALL`.
    pub fn unregister(&self) {
        self.bus.assert_on_dbus_thread();

        if !self.object_is_registered.get() {
            return;
        }

        self.bus.unregister_object_path(&self.object_path);
        self.object_is_registered.set(false);
    }

    /// Runs `export_method_and_block` for a posted request. Runs on the D-Bus
    /// thread. `ExportMethodInternal()` in C++.
    fn export_method_internal(
        self: &Rc<Self>,
        interface_name: String,
        method_name: String,
        method_call_callback: MethodCallCallback<L>,
        on_exported_callback: OnExportedCallback,
    ) {
        self.bus.assert_on_dbus_thread();

        let success =
            self.export_method_and_block(&interface_name, &method_name, &method_call_callback);
        let this = Rc::clone(self);
        self.bus.post_to_origin_task_runner(Box::new(move || {
            this.on_exported(on_exported_callback, &interface_name, &method_name, success)
        }));
    }

    /// Runs `unexport_method_and_block` for a posted request. Runs on the
    /// D-Bus thread. `UnexportMethodInternal()` in C++.
    fn unexport_method_internal(
        self: &Rc<Self>,
        interface_name: String,
        method_name: String,
        on_unexported_callback: OnExportedCallback,
    ) {
        self.bus.assert_on_dbus_thread();

        let success = self.unexport_method_and_block(&interface_name, &method_name);
        let this = Rc::clone(self);
        self.bus.post_to_origin_task_runner(Box::new(move || {
            this.on_unexported(
                on_unexported_callback,
                &interface_name,
                &method_name,
                success,
            )
        }));
    }

    /// Runs the callback of a finished export. `OnExported()` in C++.
    fn on_exported(
        &self,
        on_exported_callback: OnExportedCallback,
        interface_name: &str,
        method_name: &str,
        success: bool,
    ) {
        self.bus.assert_on_origin_thread();

        on_exported_callback(interface_name, method_name, success);
    }

    /// Runs the callback of a finished unexport. `OnUnexported()` in C++.
    fn on_unexported(
        &self,
        on_unexported_callback: OnExportedCallback,
        interface_name: &str,
        method_name: &str,
        success: bool,
    ) {
        self.bus.assert_on_origin_thread();

        on_unexported_callback(interface_name, method_name, success);
    }

    /// Sends a signal message and drops this reference to it.
    /// `SendSignalInternal()` in C++.
    fn send_signal_internal(&self, signal_message: L::Message) {
        self.bus.send(&signal_message);
    }

    /// Registers this object with the bus. Returns true on success, or if the
    /// object is already registered. `BLOCKING CALL`.
    fn register(self: &Rc<Self>) -> bool {
        self.bus.assert_on_dbus_thread();

        if self.object_is_registered.get() {
            return true;
        }

        // The bus holds the handlers, so they hold the object weakly. The
        // object outlives its registration in C++ only by convention.
        let weak = Rc::downgrade(self);
        let on_message: Rc<dyn Fn(&L::Message) -> HandlerResult> = Rc::new({
            let weak = weak.clone();
            move |raw_message: &L::Message| handle_message_thunk(&weak, raw_message)
        });
        let on_unregistered: Rc<dyn Fn()> = Rc::new(move || on_unregistered_thunk(&weak));
        let success =
            self.bus
                .try_register_object_path(&self.object_path, on_message, on_unregistered);
        if success.is_err() {
            return false;
        }

        self.object_is_registered.set(true);
        true
    }

    /// Handles an incoming message and dispatches it to the exported methods.
    /// Returns `Handled` if the object takes the message, and `NotYetHandled`
    /// otherwise. `HandleMessage()` in C++.
    fn handle_message(self: &Rc<Self>, raw_message: &L::Message) -> HandlerResult {
        self.bus.assert_on_dbus_thread();
        // ExportedObject only handles method calls. Ignore other message types
        // (for example signals).
        if L::message_type(raw_message) != crate::libdbus::DBUS_MESSAGE_TYPE_METHOD_CALL {
            return HandlerResult::NotYetHandled;
        }

        // The message is referenced, so that the method call can own it.
        let method_call: Rc<MethodCall<L>> = Rc::from(MethodCall::from_raw_message(
            self.bus.message_ref(raw_message),
        ));
        let interface = method_call.get_interface();
        let member = method_call.get_member();

        if interface.is_empty() {
            // Method calls without an interface are not supported.
            return HandlerResult::NotYetHandled;
        }

        // Check if the method is known.
        let absolute_method_name = get_absolute_member_name(&interface, &member);
        let callback = self
            .method_table
            .borrow()
            .get(&absolute_method_name)
            .cloned();
        let Some(callback) = callback else {
            return HandlerResult::NotYetHandled;
        };

        if self.bus.has_dbus_thread() {
            // Post a task to run the method on the origin thread.
            let this = Rc::clone(self);
            self.bus.post_to_origin_task_runner(Box::new(move || {
                this.run_method(&callback, method_call)
            }));
        } else {
            // Without a D-Bus thread, call the method directly.
            self.run_method(&callback, method_call);
        }

        // The response may be sent later, from `send_response()`.
        HandlerResult::Handled
    }

    /// Runs the method. Helper of `handle_message()`. `RunMethod()` in C++.
    fn run_method(
        self: &Rc<Self>,
        method_call_callback: &MethodCallCallback<L>,
        method_call: Rc<MethodCall<L>>,
    ) {
        self.bus.assert_on_origin_thread();

        // The callback may be cancelled while the message waits. Send an error
        // response then.
        if method_call_callback.is_cancelled() {
            let error_response = ErrorResponse::from_method_call(
                &method_call,
                DBUS_ERROR_UNKNOWN_METHOD,
                "Method is no longer available",
            );
            self.send_response(method_call, Some(error_response.into_response()));
            return;
        }

        let interface = method_call.get_interface();
        let member = method_call.get_member();
        let this = Rc::clone(self);
        let for_sender = Rc::clone(&method_call);
        let sender = ResponseSenderWrapper::create(
            interface,
            member,
            Box::new(move |response| this.send_response(for_sender, response)),
        );
        method_call_callback.run(&method_call, sender);
    }

    /// Sends the response to a method call. Responses are sent on the D-Bus
    /// thread. `SendResponse()` in C++.
    fn send_response(
        self: &Rc<Self>,
        method_call: Rc<MethodCall<L>>,
        response: Option<Box<Response<L>>>,
    ) {
        if self.bus.has_dbus_thread() {
            let this = Rc::clone(self);
            self.bus.post_to_dbus_task_runner(Box::new(move || {
                this.on_method_completed(method_call, response)
            }));
        } else {
            self.on_method_completed(method_call, response);
        }
    }

    /// Sends the response, or an error if there is none. `OnMethodCompleted()` in C++.
    fn on_method_completed(
        &self,
        method_call: Rc<MethodCall<L>>,
        response: Option<Box<Response<L>>>,
    ) {
        self.bus.assert_on_dbus_thread();

        // The bus may have shut down while the method ran.
        if !self.bus.is_connected() {
            return;
        }

        let Some(response) = response else {
            // Something went wrong in the method call.
            let error_response = ErrorResponse::from_method_call(
                &method_call,
                DBUS_ERROR_FAILED,
                &format!("error occurred in {}", method_call.get_member()),
            );
            if let Some(raw) = error_response.raw_message() {
                self.bus.send(raw);
            }
            return;
        };

        // The method call was successful.
        if let Some(raw) = response.raw_message() {
            self.bus.send(raw);
        }
    }

    /// Does nothing. The object is unregistered, and the bus has no more to
    /// do. `OnUnregistered()` in C++.
    fn on_unregistered(&self) {}
}

/// Redirects libdbus's message call to `handle_message()`. Returns `NotYetHandled`
/// once the object is gone. `HandleMessageThunk()` in C++.
fn handle_message_thunk<L: LibDbus + 'static, B: ExportBus<L> + 'static>(
    object: &Weak<ExportedObject<L, B>>,
    raw_message: &L::Message,
) -> HandlerResult {
    match object.upgrade() {
        Some(object) => object.handle_message(raw_message),
        None => HandlerResult::NotYetHandled,
    }
}

/// Redirects libdbus's unregister call to `on_unregistered()`.
/// `OnUnregisteredThunk()` in C++.
fn on_unregistered_thunk<L: LibDbus + 'static, B: ExportBus<L> + 'static>(
    object: &Weak<ExportedObject<L, B>>,
) {
    if let Some(object) = object.upgrade() {
        object.on_unregistered();
    }
}
