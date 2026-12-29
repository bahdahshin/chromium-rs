// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The bus that the Floss clients of this crate use, and the `CallMethod` of
//! `device/bluetooth/floss/floss_dbus_client.h`.
//!
//! The C++ clients hold a `dbus::Bus*`. The bus calls that they make are an
//! object proxy check, a method call with an error response, and the exported
//! objects for their callbacks. Those are [`FlossClientBus`]. The `dbus_s2` bus
//! does not export methods, so the caller implements this trait over the
//! `dbus_s1` exported object and the object proxies. The tests use a fake.

use std::rc::Rc;
use std::sync::atomic::Ordering;

use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{ErrorResponse, MessageWriter, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;
use device_bluetooth_s3::exported_callback_manager::ExportCallbackBus;
use device_bluetooth_s3::floss_dbus_client::{
    DBusRead, DBusWriteAll, Error, FlossDBusClient, ResponseCallback, DBUS_TIMEOUT_MS,
};

/// The reply callback of a method call with an error response.
pub type ErrorResponseCallback<L> =
    Box<dyn FnOnce(Option<&Response<L>>, Option<&ErrorResponse<L>>)>;

/// The bus calls of the Floss clients.
pub trait FlossClientBus<L: LibDbus + 'static>: ExportCallbackBus<L> {
    /// `bus->GetObjectProxy(service_name, object_path)` is not null.
    fn has_object_proxy(&self, service_name: &str, object_path: &ObjectPath) -> bool;

    /// `object_proxy->CallMethodWithErrorResponse(method_call, timeout_ms,
    /// callback)` on the proxy of `service_name` and `object_path`.
    fn call_method_with_error_response(
        &self,
        service_name: &str,
        object_path: &ObjectPath,
        method_call: &mut MethodCall<L>,
        timeout_ms: i32,
        callback: ErrorResponseCallback<L>,
    );
}

/// `FlossDBusClient::CallMethod`: calls `member` on `interface_name` of
/// `object_path` and passes the reply to `callback`. The arguments are written
/// in order.
///
/// Without a bus, `callback` gets `org.chromium.Error.DBus` with the message
/// "DBus not initialized". Without an object proxy, it gets the same error with
/// "Invalid object proxy".
#[allow(clippy::too_many_arguments)]
pub fn call_method<L, R, A>(
    bus: Option<&Rc<dyn FlossClientBus<L>>>,
    service_name: &str,
    interface_name: &str,
    object_path: &ObjectPath,
    member: &str,
    callback: ResponseCallback<R>,
    args: A,
) where
    L: LibDbus + 'static,
    R: DBusRead + Default + 'static,
    A: DBusWriteAll,
{
    let Some(bus) = bus else {
        callback(Err(Error::new(
            FlossDBusClient::ERROR_DBUS,
            "DBus not initialized",
        )));
        return;
    };
    if !bus.has_object_proxy(service_name, object_path) {
        callback(Err(Error::new(
            FlossDBusClient::ERROR_DBUS,
            "Invalid object proxy",
        )));
        return;
    }

    let mut method_call = MethodCall::<L>::new(interface_name, member);
    {
        let mut writer = MessageWriter::new(Some(&mut method_call));
        FlossDBusClient::write_all_dbus_params(&mut writer, &args);
    }
    bus.call_method_with_error_response(
        service_name,
        object_path,
        &mut method_call,
        DBUS_TIMEOUT_MS.load(Ordering::Relaxed),
        Box::new(
            move |response: Option<&Response<L>>, error: Option<&ErrorResponse<L>>| {
                FlossDBusClient::default_response_with_callback::<L, R>(callback, response, error);
            },
        ),
    );
}
