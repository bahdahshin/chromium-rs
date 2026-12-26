// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/`: the BlueZ D-Bus clients of this slice, and the
//! helpers that they share.

use std::any::Any;
use std::rc::{Rc, Weak};

use dbus_s1::message::{ErrorResponse, Message, MessageReader, Response};
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::property::{PropertyChangedCallback, PropertySet, PropertySetHolder};

pub mod bluetooth_admin_policy_client;
pub mod bluetooth_advertisement_monitor_manager_client;
pub mod bluetooth_agent_manager_client;
pub mod bluetooth_battery_client;
pub mod bluetooth_debug_manager_client;
pub mod bluetooth_gatt_manager_client;
pub mod bluetooth_gatt_service_client;

/// `base::OnceClosure`.
pub type OnceClosure = Box<dyn FnOnce()>;

/// `ErrorCallback` of the clients: it gets the name of the error and an
/// optional message.
pub type ErrorCallback = Box<dyn FnOnce(&str, &str)>;

/// `org.bluez.Adapter1`: `bluetooth_adapter::kBluetoothAdapterInterface`.
pub(crate) const BLUETOOTH_ADAPTER_INTERFACE: &str = "org.bluez.Adapter1";

/// `bluetooth_object_manager::kBluetoothObjectManagerServicePath`.
pub(crate) const BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH: &str = "/";

/// The reply callback of a method call, as `CallMethodWithErrorResponse` takes
/// it.
pub(crate) type MethodReplyCallback<T> =
    Box<dyn FnOnce(Option<&Response<T>>, Option<&ErrorResponse<T>>)>;

/// `OnMethodResponse` in the clients: runs `callback` when there is a reply.
/// Otherwise it runs `error_callback` with the name and the message of the
/// error reply. If there is no error reply either, the name is
/// `org.chromium.Error.NoResponse` and the message is `no_response_message`.
pub(crate) fn run_method_result<T: Transport>(
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
    callback: OnceClosure,
    error_callback: ErrorCallback,
    no_response_message: &str,
) {
    if response.is_some() {
        callback();
        return;
    }
    let (error_name, error_message) = match error_response {
        Some(error_response) => {
            // `ErrorResponse` derefs to `Message`, which holds the error name.
            let message: &Message<T> = error_response;
            let error_name = message.get_error_name();
            let mut reader = MessageReader::new(Some(message));
            let mut error_message = String::new();
            reader.pop_string(&mut error_message);
            (error_name, error_message)
        }
        None => (
            NO_RESPONSE_ERROR.to_string(),
            no_response_message.to_string(),
        ),
    };
    error_callback(&error_name, &error_message);
}

/// `org.chromium.Error.NoResponse`: `BluetoothAgentManagerClient::kNoResponseError`
/// and the other clients' copies of it.
pub const NO_RESPONSE_ERROR: &str = "org.chromium.Error.NoResponse";

/// The reply callback of a method call. It runs [`run_method_result`] while
/// the client `alive` refers to is still alive. Otherwise the callbacks are
/// dropped without being run, as a `BindOnce` with an invalid `WeakPtr` does.
pub(crate) fn method_reply_callback<T: Transport + 'static, S: ?Sized + 'static>(
    alive: Weak<S>,
    callback: OnceClosure,
    error_callback: ErrorCallback,
    no_response_message: &'static str,
) -> MethodReplyCallback<T> {
    Box::new(move |response, error_response| {
        if alive.strong_count() == 0 {
            return;
        }
        run_method_result(
            response,
            error_response,
            callback,
            error_callback,
            no_response_message,
        );
    })
}

/// `dbus::PropertySet` with no properties, for the clients whose objects have
/// no properties to read. Its change callback does nothing, as the C++
/// `base::DoNothing()` does.
pub struct PlainPropertySet<T: Transport> {
    property_set: Rc<PropertySet<T>>,
}

impl<T: Transport> PlainPropertySet<T> {
    /// `PropertySet(object_proxy, interface_name, base::DoNothing())`.
    pub fn new(object_proxy: Rc<ObjectProxy<T>>, interface_name: &str) -> Self {
        let callback: PropertyChangedCallback = Rc::new(|_: &str| {});
        Self {
            property_set: PropertySet::new(object_proxy, interface_name, Some(callback)),
        }
    }
}

impl<T: Transport + 'static> PropertySetHolder<T> for PlainPropertySet<T> {
    fn property_set(&self) -> &Rc<PropertySet<T>> {
        &self.property_set
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_response_error_is_the_same_in_every_client() {
        assert_eq!(NO_RESPONSE_ERROR, "org.chromium.Error.NoResponse");
        assert_eq!(
            bluetooth_agent_manager_client::NO_RESPONSE_ERROR,
            NO_RESPONSE_ERROR
        );
        assert_eq!(
            bluetooth_debug_manager_client::NO_RESPONSE_ERROR,
            NO_RESPONSE_ERROR
        );
        assert_eq!(
            bluetooth_gatt_manager_client::NO_RESPONSE_ERROR,
            NO_RESPONSE_ERROR
        );
    }
}
