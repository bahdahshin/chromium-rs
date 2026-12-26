// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/scoped_portal_request.{h,cc}`: an RAII helper
//! for a portal request. Dropping a `ScopedPortalRequest` closes the request.
//!
//! The C++ `WeakPtr` to the request, which the signal subscription uses, is a
//! `Weak` to the state here. The request holds the state through an `Rc`, and
//! the subscription holds only the `Weak`, so there is no cycle.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use remoting_base_s1::from_here;
use remoting_base_s1::loggable::Loggable;
use remoting_host_s4::linux::gvariant_ref::{GVariantRef, ObjectPath, ObjectPathCStr};
use remoting_host_s9::linux::gdbus_connection_ref::{
    CallOptions, GDBusConnectionRef, MethodSpec, SignalSubscription,
};
use remoting_host_s9::linux::portal_utils::{
    generate_portal_token, get_portal_handle, K_PORTAL_BUS_NAME,
};

use crate::linux::dbus_interfaces::org_freedesktop_portal_request::{Close, Response};

impl MethodSpec for Close {
    const INTERFACE_NAME: &'static str = Close::INTERFACE_NAME;
    const METHOD_NAME: &'static str = Close::METHOD_NAME;
    const IN_TYPE: &'static str = Close::IN_TYPE;
    const OUT_TYPE: &'static str = Close::OUT_TYPE;
}

/// The callback of `ScopedPortalRequest`: `ResponseCallback` in C++. It gets the
/// results of the request, which are an `a{sv}`, or the error.
pub type ResponseCallback = Box<dyn FnOnce(Result<GVariantRef, Loggable>)>;

/// The state that the response callback reaches through a `Weak`.
struct State {
    connection: GDBusConnectionRef,
    callback: Option<ResponseCallback>,
    subscription: Option<Box<SignalSubscription>>,
}

/// RAII helper for a portal request. Destroying a `ScopedPortalRequest` object
/// closes the request.
///
/// Usage: create the request, pass its [`ScopedPortalRequest::token`] as the
/// `handle_token` option of the portal call, and make the call. In the response
/// callback, drop the request. In the call's callback, drop the request if and
/// only if the call fails.
pub struct ScopedPortalRequest {
    state: Rc<RefCell<State>>,
    token: String,
    request_handle: ObjectPath,
}

impl ScopedPortalRequest {
    /// Creates a request and subscribes to its response. If the request handle
    /// cannot be made, `callback` is run with the error before this returns.
    pub fn new(connection: GDBusConnectionRef, callback: ResponseCallback) -> Self {
        let token = generate_portal_token("remoting_request");
        let state = Rc::new(RefCell::new(State {
            connection: connection.clone(),
            callback: Some(callback),
            subscription: None,
        }));
        let mut request = Self {
            state,
            token,
            request_handle: ObjectPath::default(),
        };

        let request_handle = match get_portal_handle(connection, "request", &request.token) {
            Ok(handle) => handle,
            Err(error) => {
                let callback = request.state.borrow_mut().callback.take();
                if let Some(callback) = callback {
                    callback(Err(error));
                }
                return request;
            }
        };
        request.request_handle = request_handle.clone();

        let weak_state: Weak<RefCell<State>> = Rc::downgrade(&request.state);
        let signal_handle = request_handle.clone();
        let signal_callback = Rc::new(
            move |_sender: String,
                  _object_path: ObjectPath,
                  _interface_name: String,
                  _signal_name: String,
                  arguments: GVariantRef| {
                // The signal has the type `(ua{sv})`. A signal of another type
                // is not delivered, since the C++ conversion of its arguments
                // fails.
                if arguments.get_type().as_str() != "(ua{sv})" {
                    return;
                }
                if let Some(state) = weak_state.upgrade() {
                    on_response(&state, &signal_handle, arguments);
                }
            },
        );
        // The handle was checked when it was made, so this always succeeds. If
        // it did not, no subscription would exist and no response would come.
        let Ok(object_path) = ObjectPathCStr::try_from(request_handle.value()) else {
            return request;
        };
        let connection = request.state.borrow().connection.clone();
        let subscription = connection.signal_subscribe_detailed::<GVariantRef>(
            Some(K_PORTAL_BUS_NAME),
            Some(object_path),
            Some(Response::INTERFACE_NAME),
            Some(Response::SIGNAL_NAME),
            signal_callback,
        );
        request.state.borrow_mut().subscription = Some(subscription);
        request
    }

    /// A token that can be used as the `handle_token` option when making a
    /// portal D-Bus call.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Closes the request. The callback will not be called after this method is
    /// called.
    pub fn close(&mut self) {
        close_state(&self.state, &self.request_handle);
    }
}

impl Drop for ScopedPortalRequest {
    fn drop(&mut self) {
        self.close();
    }
}

/// `ScopedPortalRequest::Close()`. Sends the `Close` call if the connection is
/// initialized, then drops the connection, the subscription and the callback.
/// The subscription and the callback are dropped after the borrow ends, since
/// dropping them can run code.
fn close_state(state: &RefCell<State>, request_handle: &ObjectPath) {
    let connection = {
        let state = state.borrow();
        if !state.connection.is_initialized() {
            return;
        }
        state.connection.clone()
    };
    if let Ok(object_path) = ObjectPathCStr::try_from(request_handle.value()) {
        // The C++ logs an error if the call fails. Logging is not ported, so the
        // reply is ignored.
        connection.call_method::<Close, (), ()>(
            Some(K_PORTAL_BUS_NAME),
            object_path,
            &(),
            Box::new(|_result: Result<(), Loggable>| {}),
            CallOptions::default(),
        );
    }
    let (subscription, callback) = {
        let mut state = state.borrow_mut();
        state.connection = GDBusConnectionRef::default();
        (state.subscription.take(), state.callback.take())
    };
    drop(subscription);
    drop(callback);
}

/// `ScopedPortalRequest::OnResponse()`: the signal of the response arrives.
fn on_response(state: &RefCell<State>, request_handle: &ObjectPath, arguments: GVariantRef) {
    // Prevent Close() from being called. The subscription and the connection
    // are dropped outside the borrow.
    let (subscription, connection, callback) = {
        let mut state = state.borrow_mut();
        (
            state.subscription.take(),
            std::mem::take(&mut state.connection),
            state.callback.take(),
        )
    };
    drop(subscription);
    drop(connection);

    // `callback` is empty if Close() has been called.
    let Some(callback) = callback else {
        return;
    };

    let (response_code, results): (u32, GVariantRef) = match arguments.into_value() {
        Ok(value) => value,
        Err(error) => {
            callback(Err(error));
            return;
        }
    };

    if response_code != 0 {
        // The C++ prints the results with `g_variant_print`. The port has no
        // GVariant printer, so the results are shown with `Debug`.
        callback(Err(Loggable::new(
            from_here!(),
            format!(
                "Portal request {} failed with code {}, result: {:?}",
                request_handle.value(),
                response_code,
                results
            ),
        )));
        return;
    }
    callback(Ok(results));
}

#[cfg(test)]
mod tests;
