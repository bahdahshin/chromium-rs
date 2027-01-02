// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/xdg/request.h` and `request.cc`.
//!
//! A [`Request`] calls a method of an XDG desktop portal, which replies with
//! an object path. The result comes later in a `Response` signal of that path.
//! [`Request`] closes the portal request when it is dropped, unless it has
//! been released.
//!
//! The bus and the object proxies are the traits [`PortalBus`] and
//! [`PortalProxy`]. The real [`dbus_s2::bus::Bus`] and
//! [`dbus_s2::object_proxy::ObjectProxy`] implement them below. The tests use
//! fakes.
//!
//! The C++ weak pointers are `Weak` references to the shared state of the
//! request. Callbacks that run after the request has ended do nothing, as the
//! invalidated weak pointers of the C++ code do.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::token::{SystemRandom, UnguessableToken};
use components_dbus_s1::variant::Variant;
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{
    ErrorResponse, Message, MessageReader, MessageWriter, MethodCall, Response, Signal,
};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;

use crate::read_value::read_value;
use crate::write_value::write_value;

const PORTAL_SERVICE_NAME: &str = "org.freedesktop.portal.Desktop";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";
const SIGNAL_RESPONSE: &str = "Response";

/// `ObjectProxy::TIMEOUT_USE_DEFAULT` (-1): the default timeout of the bus.
const TIMEOUT_USE_DEFAULT: i32 = -1;

/// The response code of the `Response` signal of a portal request.
const RESPONSE_SUCCESS: u32 = 0;
const RESPONSE_USER_CANCELLED: u32 = 1;
const RESPONSE_OTHER: u32 = 2;

/// Why a portal request failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseError {
    SignalConnectionFailed,
    MethodCallFailed,
    InvalidMethodResponse,
    InvalidSignalResponse,
    RequestCancelledByUser,
    RequestCancelledOther,
    InvalidResponseCode,
}

/// The results of a portal request, keyed by name.
pub type Dictionary = BTreeMap<String, Variant>;

/// The result of a portal request.
pub type Results = Result<Dictionary, ResponseError>;

/// Receives the result of a portal request.
pub type ResponseCallback = Box<dyn FnOnce(Results)>;

/// The callback of a signal, which gets each signal received.
pub type SignalCallback<L> = Rc<dyn Fn(&Signal<L>)>;

/// The callback of a method call, which gets the reply or `None`.
pub type OnMethodReply<L> = Box<dyn FnOnce(Option<&Response<L>>)>;

/// The callback of a method call, which gets the reply or the error reply.
pub type OnMethodReplyWithError<L> =
    Box<dyn FnOnce(Option<&Response<L>>, Option<&ErrorResponse<L>>)>;

/// The callback of a signal connection, which gets the signal name, the
/// interface name and whether the connection succeeded.
pub type OnSignalConnected = Box<dyn FnOnce(&str, &str, bool)>;

/// The bus that a request uses. The C++ `dbus::Bus`.
pub trait PortalBus: 'static + Sized {
    /// The message library of the bus.
    type Lib: LibDbus;
    /// The object proxy that the bus hands out.
    type Proxy: PortalProxy<Lib = Self::Lib>;

    /// Returns the unique name of the connection.
    fn connection_name(&self) -> String;

    /// Gets the object proxy for `service_name` and `object_path`.
    fn get_object_proxy(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
    ) -> Rc<Self::Proxy>;

    /// Removes the object proxy, and calls `callback` once it is detached.
    fn remove_object_proxy(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
        callback: Box<dyn FnOnce()>,
    ) -> bool;
}

/// An object proxy of a [`PortalBus`]. The C++ `dbus::ObjectProxy`.
pub trait PortalProxy: 'static {
    /// The message library of the proxy.
    type Lib: LibDbus;

    /// Connects to a signal. `on_connected` gets the result.
    fn connect_to_signal(
        self: &Rc<Self>,
        interface_name: &str,
        signal_name: &str,
        signal_callback: SignalCallback<Self::Lib>,
        on_connected: OnSignalConnected,
    );

    /// Calls a method. `callback` gets the reply, or `None` if the call failed.
    fn call_method(
        self: &Rc<Self>,
        method_call: &mut MethodCall<Self::Lib>,
        timeout_ms: i32,
        callback: OnMethodReply<Self::Lib>,
    );

    /// Calls a method. `callback` gets the reply or the error reply.
    fn call_method_with_error_response(
        self: &Rc<Self>,
        method_call: &mut MethodCall<Self::Lib>,
        timeout_ms: i32,
        callback: OnMethodReplyWithError<Self::Lib>,
    );
}

impl<T: Transport> PortalProxy for ObjectProxy<T> {
    type Lib = T;

    fn connect_to_signal(
        self: &Rc<Self>,
        interface_name: &str,
        signal_name: &str,
        signal_callback: Rc<dyn Fn(&Signal<T>)>,
        on_connected: Box<dyn FnOnce(&str, &str, bool)>,
    ) {
        ObjectProxy::connect_to_signal(
            self,
            interface_name,
            signal_name,
            signal_callback,
            on_connected,
        );
    }

    fn call_method(
        self: &Rc<Self>,
        method_call: &mut MethodCall<T>,
        timeout_ms: i32,
        callback: Box<dyn FnOnce(Option<&Response<T>>)>,
    ) {
        ObjectProxy::call_method(self, method_call, timeout_ms, callback);
    }

    fn call_method_with_error_response(
        self: &Rc<Self>,
        method_call: &mut MethodCall<T>,
        timeout_ms: i32,
        callback: Box<dyn FnOnce(Option<&Response<T>>, Option<&ErrorResponse<T>>)>,
    ) {
        ObjectProxy::call_method_with_error_response(self, method_call, timeout_ms, callback);
    }
}

impl<T: Transport> PortalBus for Bus<T> {
    type Lib = T;
    type Proxy = ObjectProxy<T>;

    fn connection_name(&self) -> String {
        self.get_connection_name()
    }

    fn get_object_proxy(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
    ) -> Rc<ObjectProxy<T>> {
        Bus::get_object_proxy(self, service_name, object_path)
    }

    fn remove_object_proxy(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
        callback: Box<dyn FnOnce()>,
    ) -> bool {
        Bus::remove_object_proxy(self, service_name, object_path, callback)
    }
}

/// The state that the C++ `Request` holds.
struct Inner<B: PortalBus> {
    /// The bus. It is taken when the request ends, so `None` means that the
    /// request has ended, as the C++ `bus_` does.
    bus: Option<Rc<B>>,
    request_object_path: ObjectPath,
    callback: Option<ResponseCallback>,
    portal_service_name: String,
    released: bool,
    method_call_pending: bool,
    long_lived: bool,
    /// Shared with the pending method reply. It asks the reply to close the
    /// request when the request was dropped before the reply came.
    close_after_reply: Rc<Cell<bool>>,
}

type Shared<B> = Rc<RefCell<Inner<B>>>;

/// A request to an XDG desktop portal.
pub struct Request<B: PortalBus> {
    inner: Shared<B>,
}

/// The portal service of a request: the default one, or a named one.
enum PortalService {
    Default,
    Named(String),
}

/// Builds the object path of a portal request, as
/// `base::nix::XdgDesktopPortalRequestPath` does: the sender without its
/// leading ':', with each '.' replaced by '_'.
pub(crate) fn xdg_desktop_portal_request_path(sender: &str, token: &str) -> String {
    let sender_name = sender.strip_prefix(':').unwrap_or(sender);
    let bus_name = sender_name.replace('.', "_");
    format!("/org/freedesktop/portal/desktop/request/{bus_name}/{token}")
}

/// Returns the state of the request if it is still alive, that is, if it has
/// not ended. Callbacks use this in place of the C++ weak pointer.
fn live<B: PortalBus>(weak: &Weak<RefCell<Inner<B>>>) -> Option<Shared<B>> {
    let shared = weak.upgrade()?;
    let alive = shared.borrow().bus.is_some();
    alive.then_some(shared)
}

impl<B: PortalBus> Request<B> {
    /// Creates a request that calls `interface_name.method_name` on
    /// `object_proxy`. `write_arguments` writes the arguments, and `options`
    /// follows them. `callback` gets the result. It may be `None`, in which
    /// case the result is dropped.
    pub fn new(
        bus: Rc<B>,
        object_proxy: &Rc<B::Proxy>,
        interface_name: &str,
        method_name: &str,
        options: Dictionary,
        callback: Option<ResponseCallback>,
        write_arguments: impl FnOnce(&mut MessageWriter<B::Lib>),
    ) -> Self {
        let request = Self::create_inner(bus, callback, false);
        request.start(
            object_proxy,
            interface_name,
            method_name,
            options,
            PortalService::Default,
            write_arguments,
        );
        request
    }

    /// Same as [`Request::new`], but the request goes to
    /// `portal_service_name`, as `CreateWithPortalServiceName` does.
    #[allow(clippy::too_many_arguments)]
    pub fn create_with_portal_service_name(
        bus: Rc<B>,
        object_proxy: &Rc<B::Proxy>,
        interface_name: &str,
        method_name: &str,
        options: Dictionary,
        callback: ResponseCallback,
        portal_service_name: &str,
        write_arguments: impl FnOnce(&mut MessageWriter<B::Lib>),
    ) -> Self {
        let request = Self::create_inner(bus, Some(callback), false);
        request.start(
            object_proxy,
            interface_name,
            method_name,
            options,
            PortalService::Named(portal_service_name.to_string()),
            write_arguments,
        );
        request
    }

    /// Same as [`Request::new`], but the request stays open after a successful
    /// response, as `CreateLongLived` does. Its signal stays connected until the
    /// request is dropped or the signal connection fails.
    pub fn create_long_lived(
        bus: Rc<B>,
        object_proxy: &Rc<B::Proxy>,
        interface_name: &str,
        method_name: &str,
        options: Dictionary,
        callback: ResponseCallback,
        write_arguments: impl FnOnce(&mut MessageWriter<B::Lib>),
    ) -> Self {
        let request = Self::create_inner(bus, Some(callback), true);
        request.start(
            object_proxy,
            interface_name,
            method_name,
            options,
            PortalService::Default,
            write_arguments,
        );
        request
    }

    fn create_inner(bus: Rc<B>, callback: Option<ResponseCallback>, long_lived: bool) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                bus: Some(bus),
                request_object_path: ObjectPath::default(),
                callback,
                portal_service_name: String::new(),
                released: false,
                method_call_pending: false,
                long_lived,
                close_after_reply: Rc::new(Cell::new(false)),
            })),
        }
    }

    /// Writes the arguments, then sends the call, as the C++ constructor does.
    fn start(
        &self,
        object_proxy: &Rc<B::Proxy>,
        interface_name: &str,
        method_name: &str,
        options: Dictionary,
        portal_service: PortalService,
        write_arguments: impl FnOnce(&mut MessageWriter<B::Lib>),
    ) {
        let mut method_call = MethodCall::<B::Lib>::new(interface_name, method_name);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            write_arguments(&mut writer);
        }
        self.initialize(object_proxy, &mut method_call, options, portal_service);
    }

    /// Sets up the response signal, writes the options and sends the call.
    fn initialize(
        &self,
        object_proxy: &Rc<B::Proxy>,
        method_call: &mut MethodCall<B::Lib>,
        mut options: Dictionary,
        portal_service: PortalService,
    ) {
        let portal_service_name = match portal_service {
            PortalService::Named(name) if !name.is_empty() => name,
            _ => PORTAL_SERVICE_NAME.to_string(),
        };
        let handle_token = UnguessableToken::create(&SystemRandom).to_string();
        let Some(bus) = self.inner.borrow().bus.clone() else {
            return;
        };
        let request_object_path = ObjectPath::new(&xdg_desktop_portal_request_path(
            &bus.connection_name(),
            &handle_token,
        ));
        {
            let mut inner = self.inner.borrow_mut();
            inner.portal_service_name = portal_service_name.clone();
            inner.request_object_path = request_object_path.clone();
        }
        connect_response_signal(
            &self.inner,
            &bus,
            &portal_service_name,
            &request_object_path,
        );

        options.insert("handle_token".to_string(), Variant::wrap(handle_token));
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            write_value(&mut writer, &options);
        }
        self.inner.borrow_mut().method_call_pending = true;

        let weak = Rc::downgrade(&self.inner);
        let close_after_reply = Rc::clone(&self.inner.borrow().close_after_reply);
        object_proxy.call_method_with_error_response(
            method_call,
            TIMEOUT_USE_DEFAULT,
            Box::new(move |response, error_response| {
                on_method_reply(
                    weak,
                    close_after_reply,
                    bus,
                    portal_service_name,
                    request_object_path,
                    response,
                    error_response,
                );
            }),
        );
    }

    /// Sets the callback. The request must not have one already.
    ///
    /// # Panics
    ///
    /// Panics if the request already has a callback, as the C++ `CHECK` does.
    pub fn set_callback(&self, callback: ResponseCallback) {
        let mut inner = self.inner.borrow_mut();
        assert!(
            inner.callback.is_none(),
            "the request already has a callback"
        );
        inner.callback = Some(callback);
    }

    /// Stops the request from closing the portal request when it is dropped.
    ///
    /// # Panics
    ///
    /// Panics if the request is long-lived, as the C++ `CHECK` does.
    pub fn release(&self) {
        let mut inner = self.inner.borrow_mut();
        assert!(!inner.long_lived, "a long-lived request cannot be released");
        inner.released = true;
    }
}

/// Connects the `Response` signal of `path` to the request, as the C++ code
/// does in `Initialize` and in `OnMethodResponse`.
fn connect_response_signal<B: PortalBus>(
    shared: &Shared<B>,
    bus: &Rc<B>,
    portal_service_name: &str,
    path: &ObjectPath,
) {
    let proxy = bus.get_object_proxy(portal_service_name, path);
    let weak_signal = Rc::downgrade(shared);
    let weak_connected = Rc::downgrade(shared);
    proxy.connect_to_signal(
        REQUEST_INTERFACE,
        SIGNAL_RESPONSE,
        Rc::new(move |signal: &Signal<B::Lib>| {
            if let Some(shared) = live(&weak_signal) {
                on_response_signal(&shared, signal);
            }
        }),
        Box::new(
            move |_interface_name: &str, _signal_name: &str, success: bool| {
                if let Some(shared) = live(&weak_connected) {
                    on_signal_connected(&shared, success);
                }
            },
        ),
    );
}

/// Handles the reply of the method call. If the request is gone, it closes the
/// portal request when the request asked for that after the reply.
fn on_method_reply<B: PortalBus>(
    weak: Weak<RefCell<Inner<B>>>,
    close_after_reply: Rc<Cell<bool>>,
    bus: Rc<B>,
    portal_service_name: String,
    expected_object_path: ObjectPath,
    response: Option<&Response<B::Lib>>,
    _error_response: Option<&ErrorResponse<B::Lib>>,
) {
    if let Some(shared) = live(&weak) {
        on_method_response(&shared, response);
        return;
    }
    if !close_after_reply.get() {
        return;
    }
    let mut object_path = ObjectPath::default();
    if let Some(response) = response {
        let message: &Message<B::Lib> = response;
        let mut reader = MessageReader::new(Some(message));
        reader.pop_object_path(&mut object_path);
    }
    if object_path != expected_object_path {
        bus.remove_object_proxy(&portal_service_name, &expected_object_path, Box::new(|| {}));
    }
    if object_path.is_valid() {
        close_request(bus, &portal_service_name, &object_path);
    }
}

/// Closes the portal request at `request_object_path`, and removes its object
/// proxy once the close call has replied.
fn close_request<B: PortalBus>(
    bus: Rc<B>,
    portal_service_name: &str,
    request_object_path: &ObjectPath,
) {
    let proxy = bus.get_object_proxy(portal_service_name, request_object_path);
    let mut method_call = MethodCall::<B::Lib>::new(REQUEST_INTERFACE, "Close");
    let portal_service_name = portal_service_name.to_string();
    let request_object_path = request_object_path.clone();
    proxy.call_method(
        &mut method_call,
        TIMEOUT_USE_DEFAULT,
        Box::new(move |_response: Option<&Response<B::Lib>>| {
            bus.remove_object_proxy(&portal_service_name, &request_object_path, Box::new(|| {}));
        }),
    );
}

/// Ends the request: removes its object proxy and drops the bus. Afterwards
/// the callbacks of the request do nothing.
fn end_request<B: PortalBus>(shared: &Shared<B>) {
    let (bus, portal_service_name, path) = {
        let mut inner = shared.borrow_mut();
        let Some(bus) = inner.bus.take() else {
            return;
        };
        (
            bus,
            inner.portal_service_name.clone(),
            inner.request_object_path.clone(),
        )
    };
    bus.remove_object_proxy(&portal_service_name, &path, Box::new(|| {}));
}

/// Handles the reply of the method call, as `OnMethodResponse` does.
fn on_method_response<B: PortalBus>(shared: &Shared<B>, response: Option<&Response<B::Lib>>) {
    shared.borrow_mut().method_call_pending = false;
    let Some(response) = response else {
        end_request(shared);
        finish(shared, Err(ResponseError::MethodCallFailed));
        return;
    };
    let message: &Message<B::Lib> = response;
    let mut reader = MessageReader::new(Some(message));
    let mut new_object_path = ObjectPath::default();
    if !reader.pop_object_path(&mut new_object_path) {
        finish(shared, Err(ResponseError::InvalidMethodResponse));
        return;
    }
    if reader.has_more_data() {
        finish(shared, Err(ResponseError::InvalidMethodResponse));
        return;
    }
    let (bus, portal_service_name, old_path) = {
        let inner = shared.borrow();
        if new_object_path == inner.request_object_path {
            return;
        }
        let Some(bus) = inner.bus.clone() else {
            return;
        };
        (
            bus,
            inner.portal_service_name.clone(),
            inner.request_object_path.clone(),
        )
    };
    bus.remove_object_proxy(&portal_service_name, &old_path, Box::new(|| {}));
    shared.borrow_mut().request_object_path = new_object_path.clone();
    connect_response_signal(shared, &bus, &portal_service_name, &new_object_path);
}

/// Handles the `Response` signal: the response code, then the results.
fn on_response_signal<B: PortalBus>(shared: &Shared<B>, signal: &Signal<B::Lib>) {
    let message: &Message<B::Lib> = signal;
    let mut reader = MessageReader::new(Some(message));
    let mut response_code = 0u32;
    if !reader.pop_uint32(&mut response_code) {
        finish(shared, Err(ResponseError::InvalidSignalResponse));
        return;
    }
    match response_code {
        RESPONSE_SUCCESS => {}
        RESPONSE_USER_CANCELLED => {
            finish(shared, Err(ResponseError::RequestCancelledByUser));
            return;
        }
        RESPONSE_OTHER => {
            finish(shared, Err(ResponseError::RequestCancelledOther));
            return;
        }
        _ => {
            finish(shared, Err(ResponseError::InvalidResponseCode));
            return;
        }
    }
    match read_value::<B::Lib, Dictionary>(&mut reader) {
        Some(results) => finish(shared, Ok(results)),
        None => finish(shared, Err(ResponseError::InvalidSignalResponse)),
    }
}

/// Handles the result of connecting the response signal.
fn on_signal_connected<B: PortalBus>(shared: &Shared<B>, success: bool) {
    if !success {
        finish(shared, Err(ResponseError::SignalConnectionFailed));
    }
}

/// Runs the callback with `result`. The request ends first, unless it is a
/// long-lived request that succeeded, or whose signal connection failed. The
/// callback is taken out before it runs, so no borrow is held while it runs.
fn finish<B: PortalBus>(shared: &Shared<B>, result: Results) {
    let keep_open = {
        let inner = shared.borrow();
        if inner.callback.is_none() {
            return;
        }
        inner.long_lived && (result.is_ok() || result == Err(ResponseError::SignalConnectionFailed))
    };
    if !keep_open {
        end_request(shared);
    }
    let callback = shared.borrow_mut().callback.take();
    if let Some(callback) = callback {
        callback(result);
    }
}

impl<B: PortalBus> Drop for Request<B> {
    /// Closes the portal request, unless it was released or has ended. If the
    /// method call is still pending, the close happens when its reply comes.
    fn drop(&mut self) {
        let (bus, path, name) = {
            let mut inner = self.inner.borrow_mut();
            if inner.released || inner.bus.is_none() {
                return;
            }
            if inner.method_call_pending {
                inner.close_after_reply.set(true);
                return;
            }
            let Some(bus) = inner.bus.take() else {
                return;
            };
            (
                bus,
                inner.request_object_path.clone(),
                inner.portal_service_name.clone(),
            )
        };
        close_request(bus, &name, &path);
    }
}
