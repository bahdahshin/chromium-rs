// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/device_authorization/device_authorization_types.h`.
//!
//! The C++ names the generated protobuf messages of the sync device
//! authorization service. Those messages are in no crate, so the message types
//! are type parameters of the result, and the rest of the header is the
//! [`DeviceAuthFetchResult`] that holds one of the messages.

/// `webauthn::DeviceAuthFetchResult`: the result of a fetch of the device
/// authorization keys. It holds the keys, or the re-authentication parameters
/// when the user must authenticate, or nothing when the fetch failed.
///
/// `Keys` stands for `GetDeviceAuthorizationKeyResponse::DeviceAuthorizationKeys`
/// and `ReAuthParams` for `GetDeviceAuthorizationKeyResponse::ReAuthParams`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceAuthFetchResult<Keys, ReAuthParams> {
    /// `std::monostate`: the fetch failed.
    Error,
    /// The keys were fetched.
    Keys(Keys),
    /// The user must re-authenticate before the keys are returned.
    ReAuthParams(ReAuthParams),
}

/// `DeviceAuthFetchResult::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceAuthFetchStatus {
    Success,
    ReAuthRequired,
    Error,
}

/// `webauthn::PopulatePlatformDataCallback`, for the request message `Request`.
pub type PopulatePlatformDataCallback<Request> = Box<dyn FnOnce(Request)>;

/// `webauthn::FetchDeviceAuthKeysCallback`.
pub type FetchDeviceAuthKeysCallback<Keys, ReAuthParams> =
    Box<dyn FnOnce(DeviceAuthFetchResult<Keys, ReAuthParams>)>;

/// `webauthn::GetCachedKeysCallback`, for the cached keys type `Cached`
/// (`CachedDeviceAuthorizationKeys` in C++).
pub type GetCachedKeysCallback<Cached> = Box<dyn FnOnce(Option<Cached>)>;

/// `webauthn::StoreKeysCallback`: `success` is true when the keys were stored.
pub type StoreKeysCallback = Box<dyn FnOnce(bool)>;

impl<Keys, ReAuthParams> DeviceAuthFetchResult<Keys, ReAuthParams> {
    /// `status()`.
    pub fn status(&self) -> DeviceAuthFetchStatus {
        match self {
            Self::Keys(_) => DeviceAuthFetchStatus::Success,
            Self::ReAuthParams(_) => DeviceAuthFetchStatus::ReAuthRequired,
            Self::Error => DeviceAuthFetchStatus::Error,
        }
    }

    /// `keys()`: the keys, if they were fetched.
    pub fn keys(&self) -> Option<&Keys> {
        match self {
            Self::Keys(keys) => Some(keys),
            _ => None,
        }
    }

    /// `reauth_params()`: the re-authentication parameters, if any.
    pub fn reauth_params(&self) -> Option<&ReAuthParams> {
        match self {
            Self::ReAuthParams(params) => Some(params),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Result = DeviceAuthFetchResult<Vec<u8>, String>;

    #[test]
    fn status_follows_the_held_value() {
        let keys: Result = DeviceAuthFetchResult::Keys(vec![1]);
        let reauth: Result = DeviceAuthFetchResult::ReAuthParams("params".to_string());
        let error: Result = DeviceAuthFetchResult::Error;
        assert_eq!(keys.status(), DeviceAuthFetchStatus::Success);
        assert_eq!(reauth.status(), DeviceAuthFetchStatus::ReAuthRequired);
        assert_eq!(error.status(), DeviceAuthFetchStatus::Error);
    }

    #[test]
    fn accessors_return_only_the_matching_value() {
        let keys: Result = DeviceAuthFetchResult::Keys(vec![1, 2]);
        assert_eq!(keys.keys(), Some(&vec![1, 2]));
        assert_eq!(keys.reauth_params(), None);

        let reauth: Result = DeviceAuthFetchResult::ReAuthParams("params".to_string());
        assert_eq!(reauth.reauth_params(), Some(&"params".to_string()));
        assert_eq!(reauth.keys(), None);

        let error: Result = DeviceAuthFetchResult::Error;
        assert_eq!(error.keys(), None);
        assert_eq!(error.reauth_params(), None);
    }
}
