// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The BlueZ GATT clients of `device/bluetooth/dbus`, and the reply handling
//! that they share.

use std::rc::Weak;

use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{ErrorResponse, MessageReader, Response};
use dbus_s2::transport::Transport;
use device_bluetooth_s1::bluetooth_gatt_service::GattErrorCode;

pub mod bluetooth_gatt_characteristic_client;
pub mod bluetooth_gatt_descriptor_client;

/// `bluetooth_object_manager::kBluetoothObjectManagerServicePath`, the path of
/// the object manager of the BlueZ service. The header is in
/// `third_party/cros_system_api`, which is not in the source tree. The value is
/// the one that BlueZ uses, and it was not compared with the header.
pub const BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH: &str = "/";

/// `BluetoothGattCharacteristicClient::kNoResponseError` and
/// `BluetoothGattDescriptorClient::kNoResponseError`. Both are the same string.
pub const NO_RESPONSE_ERROR: &str = "org.chromium.Error.NoResponse";

/// `ErrorCallback`: the error name and the error message.
pub type ErrorCallback = Box<dyn FnOnce(String, String)>;

/// `ValueCallback`: the error code, if any, and the value.
pub type ValueCallback = Box<dyn FnOnce(Option<GattErrorCode>, Vec<u8>)>;

/// `base::OnceClosure`.
pub type OnceClosure = Box<dyn FnOnce()>;

/// The reply callback of a method call: the reply, or the error reply.
pub type ReplyCallback<T> = Box<dyn FnOnce(Option<&Response<T>>, Option<&ErrorResponse<T>>)>;

/// `OnError`: the error name and message of a failed reply. A missing reply is
/// `org.chromium.Error.NoResponse` with an empty message.
pub fn on_error<L: LibDbus>(
    error_callback: ErrorCallback,
    error_response: Option<&ErrorResponse<L>>,
) {
    let (error_name, error_message) = match error_response {
        Some(error) => {
            let error_name = error.get_error_name();
            let mut reader = MessageReader::new(Some(&***error));
            let mut error_message = String::new();
            let _ = reader.pop_string(&mut error_message);
            (error_name, error_message)
        }
        None => (NO_RESPONSE_ERROR.to_string(), String::new()),
    };
    error_callback(error_name, error_message);
}

/// `OnMethodResponse`: runs `callback` on success, else `OnError`.
fn on_method_response<T: Transport>(
    callback: OnceClosure,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    if response.is_some() {
        callback();
    } else {
        on_error(error_callback, error_response);
    }
}

/// `OnValueResponse`: reads the bytes of the reply and runs `callback` with no
/// error code. A reply whose bytes cannot be read gives an empty value.
fn on_value_response<T: Transport>(
    callback: ValueCallback,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    let Some(response) = response else {
        on_error(error_callback, error_response);
        return;
    };
    let mut reader = MessageReader::new(Some(&**response));
    let mut bytes = Vec::new();
    if !reader.pop_array_of_bytes(&mut bytes) {
        // DVLOG(2): error reading array of bytes in ValueCallback.
        bytes.clear();
    }
    callback(None, bytes);
}

/// The reply callback of a method whose reply only says success. The callbacks
/// are dropped without running once the client that `owner` points to is gone,
/// as the C++ `WeakPtr` does.
pub fn method_reply<T: Transport, O: 'static>(
    owner: &Weak<O>,
    callback: OnceClosure,
    error_callback: ErrorCallback,
) -> ReplyCallback<T> {
    let owner = owner.clone();
    Box::new(move |response, error_response| {
        if owner.strong_count() > 0 {
            on_method_response(callback, error_callback, response, error_response);
        }
    })
}

/// The reply callback of `ReadValue`. See [`method_reply`].
pub fn value_reply<T: Transport, O: 'static>(
    owner: &Weak<O>,
    callback: ValueCallback,
    error_callback: ErrorCallback,
) -> ReplyCallback<T> {
    let owner = owner.clone();
    Box::new(move |response, error_response| {
        if owner.strong_count() > 0 {
            on_value_response(callback, error_callback, response, error_response);
        }
    })
}
