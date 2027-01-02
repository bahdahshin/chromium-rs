// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/cmtg_device_key_provider.h`.
//!
//! `CmtgDeviceKeyProvider` is the interface of the services that vend device
//! keys for Credential Manager Trust Group (CMTG) operations. The C++ class
//! derives from `KeyedService`, whose lifetime lands in the owner of the
//! provider in Rust, so that base is not ported.

/// `CmtgDeviceKeyProvider::Error`: why a request for device keys failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The request could not be completed due to a network or HTTP error.
    NetworkError,
    /// The server's response could not be parsed.
    ParseError,
    /// An OAuth access token for the request could not be fetched.
    AccessTokenError,
}

/// `CmtgDeviceKeyProvider::Operation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// Calls GetCmtgWrapperKeys to fetch wrapper keys for all devices in the
    /// trust group.
    GetAssertion,
    /// Calls GetOrCreateCmtgWrapperKey to fetch or create the calling device's
    /// own wrapper key.
    MakeCredential,
}

/// The raw keys that a successful request returns, in the order of the server.
pub type Keys = Vec<Vec<u8>>;

/// The result that a request passes to its callback.
pub type KeysResult = Result<Keys, Error>;

/// `CmtgDeviceKeyProvider::Callback`. It runs at most once.
pub type Callback = Box<dyn FnOnce(KeysResult)>;

/// Handle to an ongoing asynchronous request. Dropping it cancels the request,
/// and its callback does not run.
pub trait Request {}

/// Interface representing a service that vends device keys for CMTG key
/// operations.
pub trait CmtgDeviceKeyProvider {
    /// Fetches the device keys for `operation`. `callback` runs later, and never
    /// inside this call.
    fn get_device_keys(&self, operation: Operation, callback: Callback) -> Box<dyn Request>;
}
