// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/object_proxy.h` and `dbus/object_proxy.cc`.
//!
//! [`ObjectProxy`] calls methods of a remote object and receives its signals.
//! It is made by [`Bus::get_object_proxy`] and held in an `Rc`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use dbus_s1::error::Error;
use dbus_s1::libdbus::{DBUS_MESSAGE_TYPE_ERROR, DBUS_MESSAGE_TYPE_SIGNAL};
use dbus_s1::message::{ErrorResponse, Message, MessageReader, MethodCall, Response, Signal};
use dbus_s1::object_path::ObjectPath;

use crate::bus::{Bus, GetServiceOwnerOption};
use crate::transport::{
    FilterKey, HandlerResult, Transport, DBUS_INTERFACE_DBUS, DBUS_SERVICE_DBUS,
};

/// `kErrorServiceUnknown`.
const ERROR_SERVICE_UNKNOWN: &str = "org.freedesktop.DBus.Error.ServiceUnknown";
/// `kErrorObjectUnknown`.
const ERROR_OBJECT_UNKNOWN: &str = "org.freedesktop.DBus.Error.UnknownObject";
/// `kDBusSystemObjectPath`.
const DBUS_SYSTEM_OBJECT_PATH: &str = "/org/freedesktop/DBus";
/// `kNameOwnerChangedMember`.
const NAME_OWNER_CHANGED_MEMBER: &str = "NameOwnerChanged";
/// The `NameOwnerChanged` signal, as the absolute name `interface.member`.
const NAME_OWNER_CHANGED_ABSOLUTE_NAME: &str = "org.freedesktop.DBus.NameOwnerChanged";

/// Identifies the filter that an object proxy installs.
const FILTER_OBJECT_PROXY: usize = 3;

/// Returns the absolute name of a member, `interface.member`, which is
/// `GetAbsoluteMemberName()` in `dbus/util.h`.
fn absolute_member_name(interface_name: &str, member_name: &str) -> String {
    format!("{interface_name}.{member_name}")
}

/// Holds the callback of a method call until it is run on the origin thread.
struct ReplyCallbackHolder<T: Transport> {
    callback: Option<Box<dyn FnOnce(Option<&Response<T>>, Option<&ErrorResponse<T>>)>>,
}

impl<T: Transport> ReplyCallbackHolder<T> {
    fn new(callback: Box<dyn FnOnce(Option<&Response<T>>, Option<&ErrorResponse<T>>)>) -> Self {
        Self {
            callback: Some(callback),
        }
    }

    /// Takes the callback. It is taken once, so later calls return None.
    fn release_callback(
        &mut self,
    ) -> Option<Box<dyn FnOnce(Option<&Response<T>>, Option<&ErrorResponse<T>>)>> {
        self.callback.take()
    }
}

/// Calls methods of a remote object and receives its signals. Always held in
/// an `Rc`, which the bus returns from [`Bus::get_object_proxy`].
///
/// Callbacks run on the origin task runner, with the reply or the error.
pub struct ObjectProxy<T: Transport> {
    self_weak: Weak<Self>,
    bus: Rc<Bus<T>>,
    service_name: String,
    object_path: ObjectPath,
    method_table: RefCell<BTreeMap<String, Vec<Rc<dyn Fn(&Signal<T>)>>>>,
    name_owner_changed_callback: RefCell<Option<Rc<dyn Fn(&str, &str)>>>,
    wait_for_service_to_be_available_callbacks: RefCell<Vec<Box<dyn FnOnce(bool)>>>,
    match_rules: RefCell<BTreeSet<String>>,
    ignore_service_unknown_errors: bool,
    service_name_owner: RefCell<String>,
    pending_calls: RefCell<BTreeMap<usize, T::PendingCall>>,
}

impl<T: Transport> ObjectProxy<T> {
    /// No options.
    pub const DEFAULT_OPTIONS: i32 = 0;
    /// Do not log `ServiceUnknown` and `UnknownObject` errors.
    pub const IGNORE_SERVICE_UNKNOWN_ERRORS: i32 = 1 << 0;
    /// Use the default timeout of the connection.
    pub const TIMEOUT_USE_DEFAULT: i32 = -1;
    /// The longest timeout that ChromeOS allows, `base::Hours(1)` in milliseconds.
    pub const TIMEOUT_MAX: i32 = 3_600_000;

    /// Makes an object proxy for `service_name` and `object_path`. The C++
    /// constructor is public, but in Rust the bus makes it, through
    /// [`Bus::get_object_proxy`]. The object path is not checked.
    pub(crate) fn new(
        bus: &Rc<Bus<T>>,
        service_name: &str,
        object_path: &ObjectPath,
        options: i32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            self_weak: weak.clone(),
            bus: bus.clone(),
            service_name: service_name.to_string(),
            object_path: object_path.clone(),
            method_table: RefCell::new(BTreeMap::new()),
            name_owner_changed_callback: RefCell::new(None),
            wait_for_service_to_be_available_callbacks: RefCell::new(Vec::new()),
            match_rules: RefCell::new(BTreeSet::new()),
            ignore_service_unknown_errors: options & Self::IGNORE_SERVICE_UNKNOWN_ERRORS != 0,
            service_name_owner: RefCell::new(String::new()),
            pending_calls: RefCell::new(BTreeMap::new()),
        })
    }

    /// Returns the object path of the proxy.
    pub fn object_path(&self) -> &ObjectPath {
        &self.object_path
    }

    /// Calls a method and blocks until the reply comes back. Returns the reply,
    /// or the error that was returned or that happened while sending.
    pub fn call_method_and_block(
        &self,
        method_call: &mut MethodCall<T>,
        timeout_ms: i32,
    ) -> Result<Box<Response<T>>, Error> {
        self.bus.assert_on_dbus_thread();
        if !self.bus.connect()
            || !method_call.set_destination(&self.service_name)
            || !method_call.set_path(&self.object_path)
        {
            return Err(Error::default());
        }
        let Some(request) = method_call.raw_message() else {
            return Err(Error::default());
        };
        let result = self.bus.send_with_reply_and_block(request, timeout_ms);
        if let Err(error) = &result {
            let _ = self.log_method_call_failure(
                &method_call.get_interface(),
                &method_call.get_member(),
                error.name(),
                error.message(),
            );
        }
        result
    }

    /// Calls a method and calls `callback` with the reply on the origin task
    /// runner. `callback` gets None if the call failed.
    pub fn call_method(
        self: &Rc<Self>,
        method_call: &mut MethodCall<T>,
        timeout_ms: i32,
        callback: Box<dyn FnOnce(Option<&Response<T>>)>,
    ) {
        let interface_name = method_call.get_interface();
        let method_name = method_call.get_member();
        let this = self.clone();
        let internal_callback = Box::new(
            move |response: Option<&Response<T>>, error_response: Option<&ErrorResponse<T>>| {
                this.on_call_method(
                    &interface_name,
                    &method_name,
                    callback,
                    response,
                    error_response,
                );
            },
        );
        self.call_method_with_error_response(method_call, timeout_ms, internal_callback);
    }

    /// Calls a method and calls `callback` with the reply, or with the error
    /// reply, on the origin task runner.
    pub fn call_method_with_error_response(
        self: &Rc<Self>,
        method_call: &mut MethodCall<T>,
        timeout_ms: i32,
        callback: Box<dyn FnOnce(Option<&Response<T>>, Option<&ErrorResponse<T>>)>,
    ) {
        self.bus.assert_on_origin_thread();
        let holder = ReplyCallbackHolder::new(callback);
        let request = if method_call.set_destination(&self.service_name)
            && method_call.set_path(&self.object_path)
        {
            method_call.raw_message().map(T::message_ref)
        } else {
            None
        };
        let Some(request_message) = request else {
            self.post_reply_failure(holder);
            return;
        };
        let this = self.clone();
        self.bus.post_to_dbus(move || {
            this.start_async_method_call(timeout_ms, request_message, holder)
        });
    }

    /// Connects to a signal, and calls `on_connected_callback` with the result
    /// on the origin task runner.
    pub fn connect_to_signal(
        self: &Rc<Self>,
        interface_name: &str,
        signal_name: &str,
        signal_callback: Rc<dyn Fn(&Signal<T>)>,
        on_connected_callback: Box<dyn FnOnce(&str, &str, bool)>,
    ) {
        self.bus.assert_on_origin_thread();
        if self.bus.has_dbus_thread() {
            let this = self.clone();
            let interface = interface_name.to_string();
            let signal = signal_name.to_string();
            self.bus.post_to_dbus(move || {
                let success =
                    this.connect_to_signal_and_block(&interface, &signal, signal_callback);
                this.bus
                    .post_to_origin(move || on_connected_callback(&interface, &signal, success));
            });
        } else {
            let success =
                self.connect_to_signal_and_block(interface_name, signal_name, signal_callback);
            on_connected_callback(interface_name, signal_name, success);
        }
    }

    /// Connects to a signal and blocks until the match rule is added.
    /// Returns false if that failed.
    pub fn connect_to_signal_and_block(
        &self,
        interface_name: &str,
        signal_name: &str,
        signal_callback: Rc<dyn Fn(&Signal<T>)>,
    ) -> bool {
        self.bus.assert_on_dbus_thread();
        if !self.connect_to_name_owner_changed_signal() {
            return false;
        }
        let absolute_signal_name = absolute_member_name(interface_name, signal_name);
        let match_rule = format!(
            "type='signal', sender='{}', interface='{}', member='{}', path='{}'",
            self.service_name,
            interface_name,
            signal_name,
            self.object_path.value()
        );
        self.add_match_rule_with_callback(&match_rule, &absolute_signal_name, signal_callback)
    }

    /// Sets the callback for changes of the owner of the service.
    pub fn set_name_owner_changed_callback(self: &Rc<Self>, callback: Rc<dyn Fn(&str, &str)>) {
        self.bus.assert_on_origin_thread();
        *self.name_owner_changed_callback.borrow_mut() = Some(callback);
        let this = self.clone();
        self.bus
            .post_to_dbus(move || this.try_connect_to_name_owner_changed_signal());
    }

    /// Calls `callback` with true once the service is available, or with false
    /// if the bus cannot tell.
    pub fn wait_for_service_to_be_available(self: &Rc<Self>, callback: Box<dyn FnOnce(bool)>) {
        self.bus.assert_on_origin_thread();
        self.wait_for_service_to_be_available_callbacks
            .borrow_mut()
            .push(callback);
        let this = self.clone();
        self.bus
            .post_to_dbus(move || this.wait_for_service_to_be_available_internal());
    }

    /// Removes the match rules and cancels the pending calls. Called by the bus
    /// when it shuts down or when the proxy is removed.
    pub fn detach(&self) {
        self.bus.assert_on_dbus_thread();
        if self.bus.is_connected() {
            self.bus.remove_filter_function(self.filter_key());
        }
        let match_rules = std::mem::take(&mut *self.match_rules.borrow_mut());
        for match_rule in match_rules {
            let mut error = Error::default();
            self.bus.remove_match(&match_rule, &mut error);
        }
        let pending_calls = std::mem::take(&mut *self.pending_calls.borrow_mut());
        for (_, pending_call) in pending_calls {
            T::pending_cancel(&pending_call);
        }
    }

    fn start_async_method_call(
        self: &Rc<Self>,
        timeout_ms: i32,
        request_message: T::Message,
        holder: ReplyCallbackHolder<T>,
    ) {
        self.bus.assert_on_dbus_thread();
        if !self.bus.connect() || !self.bus.set_up_async_operations() {
            self.post_reply_failure(holder);
            return;
        }
        let Some(pending_call) = self.bus.send_with_reply(&request_message, timeout_ms) else {
            self.post_reply_failure(holder);
            return;
        };
        let key = T::pending_key(&pending_call);
        let weak = self.self_weak.clone();
        let notify = Box::new(move |completed: &T::PendingCall| {
            if let Some(this) = weak.upgrade() {
                this.on_pending_call_is_complete(holder, completed);
            }
        });
        T::pending_set_notify(&pending_call, notify);
        self.pending_calls.borrow_mut().insert(key, pending_call);
    }

    fn on_pending_call_is_complete(
        &self,
        holder: ReplyCallbackHolder<T>,
        pending_call: &T::PendingCall,
    ) {
        self.bus.assert_on_dbus_thread();
        let reply = T::pending_steal_reply(pending_call);
        let (response, error_response): (Option<Box<Response<T>>>, Option<Box<ErrorResponse<T>>>) =
            match reply {
                // The C++ code dereferences a null reply here. The port reports
                // it as a failed call.
                None => (None, None),
                Some(message) => {
                    if T::message_type(&message) == DBUS_MESSAGE_TYPE_ERROR {
                        (None, Some(ErrorResponse::from_raw_message(message)))
                    } else {
                        (Some(Response::from_raw_message(message)), None)
                    }
                }
            };
        if let Some(this) = self.self_weak.upgrade() {
            self.bus.post_to_origin(move || {
                this.run_response_or_error_callback(
                    holder,
                    response.as_deref(),
                    error_response.as_deref(),
                )
            });
        }
        self.pending_calls
            .borrow_mut()
            .remove(&T::pending_key(pending_call));
    }

    fn run_response_or_error_callback(
        &self,
        mut holder: ReplyCallbackHolder<T>,
        response: Option<&Response<T>>,
        error_response: Option<&ErrorResponse<T>>,
    ) {
        self.bus.assert_on_origin_thread();
        if let Some(callback) = holder.release_callback() {
            callback(response, error_response);
        }
    }

    /// Runs the callback of a call that could not be sent, with no reply.
    fn post_reply_failure(self: &Rc<Self>, holder: ReplyCallbackHolder<T>) {
        let this = self.clone();
        self.bus
            .post_to_origin(move || this.run_response_or_error_callback(holder, None, None));
    }

    fn connect_to_name_owner_changed_signal(&self) -> bool {
        self.bus.assert_on_dbus_thread();
        if !self.bus.connect() || !self.bus.set_up_async_operations() {
            return false;
        }
        self.bus
            .add_filter_function(self.filter_key(), self.make_filter());
        let name_owner_changed_match_rule = format!(
            "type='signal',interface='org.freedesktop.DBus',member='NameOwnerChanged',path='/org/freedesktop/DBus',sender='org.freedesktop.DBus',arg0='{}'",
            self.service_name
        );
        let success = self.add_match_rule_without_callback(
            &name_owner_changed_match_rule,
            NAME_OWNER_CHANGED_ABSOLUTE_NAME,
        );
        self.update_name_owner_and_block();
        success
    }

    fn try_connect_to_name_owner_changed_signal(&self) {
        self.bus.assert_on_dbus_thread();
        // A failure is logged in C++, which is left out here.
        self.connect_to_name_owner_changed_signal();
    }

    fn wait_for_service_to_be_available_internal(self: &Rc<Self>) {
        self.bus.assert_on_dbus_thread();
        if !self.connect_to_name_owner_changed_signal() {
            self.post_run_wait_callbacks(false);
            return;
        }
        let service_is_available = !self.service_name_owner.borrow().is_empty();
        if service_is_available {
            self.post_run_wait_callbacks(true);
        }
    }

    fn post_run_wait_callbacks(self: &Rc<Self>, service_is_available: bool) {
        let this = self.clone();
        self.bus.post_to_origin(move || {
            this.run_wait_for_service_to_be_available_callbacks(service_is_available)
        });
    }

    /// Handles a message from the bus for this proxy, as the filter of the
    /// proxy does. The C++ `HandleMessageThunk` calls this with the proxy.
    fn handle_message_thunk(weak: &Weak<Self>, raw_message: &T::Message) -> HandlerResult {
        match weak.upgrade() {
            Some(this) => this.handle_message(raw_message),
            None => HandlerResult::NotYetHandled,
        }
    }

    fn handle_message(&self, raw_message: &T::Message) -> HandlerResult {
        self.bus.assert_on_dbus_thread();
        if T::message_type(raw_message) != DBUS_MESSAGE_TYPE_SIGNAL {
            return HandlerResult::NotYetHandled;
        }
        let signal = Signal::<T>::from_raw_message(T::message_ref(raw_message));
        let path = signal.get_path();
        if path != self.object_path {
            if path.value() == DBUS_SYSTEM_OBJECT_PATH
                && signal.get_member() == NAME_OWNER_CHANGED_MEMBER
            {
                return self.handle_name_owner_changed(signal);
            }
            return HandlerResult::NotYetHandled;
        }
        let sender = signal.get_sender();
        if *self.service_name_owner.borrow() != sender {
            return HandlerResult::NotYetHandled;
        }
        let interface = signal.get_interface();
        let member = signal.get_member();
        let absolute_signal_name = absolute_member_name(&interface, &member);
        let callbacks = match self.method_table.borrow().get(&absolute_signal_name) {
            Some(callbacks) => callbacks.clone(),
            None => return HandlerResult::NotYetHandled,
        };
        if self.bus.has_dbus_thread() {
            if let Some(this) = self.self_weak.upgrade() {
                self.bus
                    .post_to_origin(move || this.run_method(callbacks, signal));
            }
        } else {
            self.run_method(callbacks, signal);
        }
        HandlerResult::NotYetHandled
    }

    fn run_method(&self, signal_callbacks: Vec<Rc<dyn Fn(&Signal<T>)>>, signal: Box<Signal<T>>) {
        self.bus.assert_on_origin_thread();
        for signal_callback in &signal_callbacks {
            signal_callback(&*signal);
        }
        // C++ posts the deletion to the D-Bus thread. Here the signal is freed now.
        drop(signal);
    }

    fn log_method_call_failure(
        &self,
        interface_name: &str,
        method_name: &str,
        error_name: &str,
        error_message: &str,
    ) -> Option<String> {
        if self.ignore_service_unknown_errors
            && (error_name == ERROR_SERVICE_UNKNOWN || error_name == ERROR_OBJECT_UNKNOWN)
        {
            return None;
        }
        Some(format!(
            "Failed to call method: {}.{}: object_path= {}: {}: {}",
            interface_name,
            method_name,
            self.object_path.value(),
            error_name,
            error_message
        ))
    }

    fn on_call_method(
        &self,
        interface_name: &str,
        method_name: &str,
        response_callback: Box<dyn FnOnce(Option<&Response<T>>)>,
        response: Option<&Response<T>>,
        error_response: Option<&ErrorResponse<T>>,
    ) {
        if let Some(response) = response {
            response_callback(Some(response));
            return;
        }
        let (error_name, error_message) = match error_response {
            Some(error_response) => {
                let message: &Message<T> = error_response;
                let mut reader = MessageReader::new(Some(message));
                let mut error_message = String::new();
                reader.pop_string(&mut error_message);
                (error_response.get_error_name(), error_message)
            }
            None => ("unknown error type".to_string(), String::new()),
        };
        let _ =
            self.log_method_call_failure(interface_name, method_name, &error_name, &error_message);
        response_callback(None);
    }

    fn add_match_rule_with_callback(
        &self,
        match_rule: &str,
        absolute_signal_name: &str,
        signal_callback: Rc<dyn Fn(&Signal<T>)>,
    ) -> bool {
        debug_assert!(!match_rule.is_empty());
        debug_assert!(!absolute_signal_name.is_empty());
        self.bus.assert_on_dbus_thread();
        if !self.match_rules.borrow().contains(match_rule) {
            let mut error = Error::default();
            self.bus.add_match(match_rule, &mut error);
            if error.is_valid() {
                return false;
            }
            self.match_rules.borrow_mut().insert(match_rule.to_string());
        }
        self.method_table
            .borrow_mut()
            .entry(absolute_signal_name.to_string())
            .or_default()
            .push(signal_callback);
        true
    }

    fn add_match_rule_without_callback(
        &self,
        match_rule: &str,
        absolute_signal_name: &str,
    ) -> bool {
        debug_assert!(!match_rule.is_empty());
        debug_assert!(!absolute_signal_name.is_empty());
        self.bus.assert_on_dbus_thread();
        if self.match_rules.borrow().contains(match_rule) {
            return true;
        }
        let mut error = Error::default();
        self.bus.add_match(match_rule, &mut error);
        if error.is_valid() {
            return false;
        }
        self.match_rules.borrow_mut().insert(match_rule.to_string());
        true
    }

    fn update_name_owner_and_block(&self) {
        self.bus.assert_on_dbus_thread();
        let owner = self
            .bus
            .get_service_owner_and_block(&self.service_name, GetServiceOwnerOption::SuppressErrors);
        *self.service_name_owner.borrow_mut() = owner;
    }

    fn handle_name_owner_changed(&self, signal: Box<Signal<T>>) -> HandlerResult {
        self.bus.assert_on_dbus_thread();
        if signal.get_member() == NAME_OWNER_CHANGED_MEMBER
            && signal.get_interface() == DBUS_INTERFACE_DBUS
            && signal.get_sender() == DBUS_SERVICE_DBUS
        {
            let message: &Message<T> = &signal;
            let mut reader = MessageReader::new(Some(message));
            let mut name = String::new();
            let mut old_owner = String::new();
            let mut new_owner = String::new();
            if reader.pop_string(&mut name)
                && reader.pop_string(&mut old_owner)
                && reader.pop_string(&mut new_owner)
                && name == self.service_name
            {
                *self.service_name_owner.borrow_mut() = new_owner.clone();
                if let Some(this) = self.self_weak.upgrade() {
                    let (old, new) = (old_owner.clone(), new_owner.clone());
                    self.bus
                        .post_to_origin(move || this.run_name_owner_changed_callback(&old, &new));
                }
                let service_is_available = !self.service_name_owner.borrow().is_empty();
                if service_is_available {
                    if let Some(this) = self.self_weak.upgrade() {
                        self.bus.post_to_origin(move || {
                            this.run_wait_for_service_to_be_available_callbacks(true)
                        });
                    }
                }
            }
        }
        HandlerResult::NotYetHandled
    }

    fn run_name_owner_changed_callback(&self, old_owner: &str, new_owner: &str) {
        self.bus.assert_on_origin_thread();
        let callback = self.name_owner_changed_callback.borrow().clone();
        if let Some(callback) = callback {
            callback(old_owner, new_owner);
        }
    }

    fn run_wait_for_service_to_be_available_callbacks(&self, service_is_available: bool) {
        self.bus.assert_on_origin_thread();
        let callbacks =
            std::mem::take(&mut *self.wait_for_service_to_be_available_callbacks.borrow_mut());
        for callback in callbacks {
            callback(service_is_available);
        }
    }

    /// The key of this proxy's filter, which is how the bus finds it.
    fn filter_key(&self) -> FilterKey {
        (FILTER_OBJECT_PROXY, self as *const Self as usize)
    }

    /// Returns the filter that calls [`ObjectProxy::handle_message_thunk`].
    fn make_filter(&self) -> Rc<dyn Fn(&T::Message) -> HandlerResult> {
        let weak = self.self_weak.clone();
        Rc::new(move |message: &T::Message| Self::handle_message_thunk(&weak, message))
    }
}

impl<T: Transport> Drop for ObjectProxy<T> {
    fn drop(&mut self) {
        debug_assert!(self.pending_calls.borrow().is_empty());
    }
}
