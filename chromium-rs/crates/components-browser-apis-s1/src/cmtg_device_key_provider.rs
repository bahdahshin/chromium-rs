// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/cmtg_device_key_provider.h`.
//!
//! [`CmtgDeviceKeyProvider`] fetches the device keys of the CMTG flow. The C++
//! class is a keyed service with one pure virtual method, so it is a trait with
//! [`KeyedService`] as a supertrait. The C++ `Request` is a base class that
//! callers hold to keep a request alive, so it is a trait too.

use components_feature_engagement_s1::keyed_service::KeyedService;

/// `webauthn::CmtgDeviceKeyProvider::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmtgDeviceKeyError {
    NetworkError,
    ParseError,
    AccessTokenError,
}

/// `webauthn::CmtgDeviceKeyProvider::Operation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmtgDeviceKeyOperation {
    GetAssertion,
    MakeCredential,
}

/// `CmtgDeviceKeyProvider::Callback`: the device keys, or the error.
pub type CmtgDeviceKeyCallback = Box<dyn FnOnce(Result<Vec<Vec<u8>>, CmtgDeviceKeyError>)>;

/// `CmtgDeviceKeyProvider::Request`: the handle of a pending request. Dropping
/// it is what the C++ caller does with the `unique_ptr`.
pub trait CmtgDeviceKeyRequest {}

/// `webauthn::CmtgDeviceKeyProvider`.
pub trait CmtgDeviceKeyProvider: KeyedService {
    /// `GetDeviceKeys(operation, callback)`.
    fn get_device_keys(
        &mut self,
        operation: CmtgDeviceKeyOperation,
        callback: CmtgDeviceKeyCallback,
    ) -> Box<dyn CmtgDeviceKeyRequest>;
}
