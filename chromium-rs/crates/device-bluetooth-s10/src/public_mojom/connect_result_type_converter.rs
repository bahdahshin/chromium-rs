// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/public/mojom/connect_result_type_converter.h`:
//! the `TypeConverter` from `BluetoothDevice::ConnectErrorCode` to
//! `bluetooth::mojom::ConnectResult`.
//!
//! The C++ `NUM_CONNECT_ERROR_CODES` value is a count, not a code, so the Rust
//! enum has no variant for it. Its case is `NOTREACHED`, which the Rust match
//! does not need.

use chromium_mojom::device::bluetooth::public::mojom::adapter::ConnectResult;
use device_bluetooth_s3::bluetooth_device::ConnectErrorCode;

/// `TypeConverter<bluetooth::mojom::ConnectResult,
/// device::BluetoothDevice::ConnectErrorCode>::Convert`.
pub fn convert_connect_error_code(input: ConnectErrorCode) -> ConnectResult {
    match input {
        ConnectErrorCode::AuthCanceled => ConnectResult::AUTH_CANCELED,
        ConnectErrorCode::AuthFailed => ConnectResult::AUTH_FAILED,
        ConnectErrorCode::AuthRejected => ConnectResult::AUTH_REJECTED,
        ConnectErrorCode::AuthTimeout => ConnectResult::AUTH_TIMEOUT,
        ConnectErrorCode::Failed => ConnectResult::FAILED,
        ConnectErrorCode::InProgress => ConnectResult::INPROGRESS,
        ConnectErrorCode::Unknown => ConnectResult::UNKNOWN,
        ConnectErrorCode::UnsupportedDevice => ConnectResult::UNSUPPORTED_DEVICE,
        ConnectErrorCode::DeviceNotReady => ConnectResult::NOT_READY,
        ConnectErrorCode::AlreadyConnected => ConnectResult::ALREADY_CONNECTED,
        ConnectErrorCode::DeviceAlreadyExists => ConnectResult::ALREADY_EXISTS,
        ConnectErrorCode::DeviceUnconnected => ConnectResult::NOT_CONNECTED,
        ConnectErrorCode::DoesNotExist => ConnectResult::DOES_NOT_EXIST,
        ConnectErrorCode::InvalidArgs => ConnectResult::INVALID_ARGS,
        ConnectErrorCode::NonAuthTimeout => ConnectResult::NON_AUTH_TIMEOUT,
        ConnectErrorCode::NoMemory => ConnectResult::NO_MEMORY,
        ConnectErrorCode::JniEnvironment => ConnectResult::JNI_ENVIRONMENT,
        ConnectErrorCode::JniThreadAttach => ConnectResult::JNI_THREAD_ATTACH,
        ConnectErrorCode::Wakelock => ConnectResult::WAKELOCK,
        ConnectErrorCode::UnexpectedState => ConnectResult::UNEXPECTED_STATE,
        ConnectErrorCode::Socket => ConnectResult::SOCKET,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every error code has its own result, and none of them is success.
    #[test]
    fn every_error_code_maps_to_a_failure_result() {
        let codes = [
            ConnectErrorCode::AuthCanceled,
            ConnectErrorCode::AuthFailed,
            ConnectErrorCode::AuthRejected,
            ConnectErrorCode::AuthTimeout,
            ConnectErrorCode::Failed,
            ConnectErrorCode::InProgress,
            ConnectErrorCode::Unknown,
            ConnectErrorCode::UnsupportedDevice,
            ConnectErrorCode::DeviceNotReady,
            ConnectErrorCode::AlreadyConnected,
            ConnectErrorCode::DeviceAlreadyExists,
            ConnectErrorCode::DeviceUnconnected,
            ConnectErrorCode::DoesNotExist,
            ConnectErrorCode::InvalidArgs,
            ConnectErrorCode::NonAuthTimeout,
            ConnectErrorCode::NoMemory,
            ConnectErrorCode::JniEnvironment,
            ConnectErrorCode::JniThreadAttach,
            ConnectErrorCode::Wakelock,
            ConnectErrorCode::UnexpectedState,
            ConnectErrorCode::Socket,
        ];
        for code in codes {
            assert_ne!(convert_connect_error_code(code), ConnectResult::SUCCESS);
        }
    }
}
