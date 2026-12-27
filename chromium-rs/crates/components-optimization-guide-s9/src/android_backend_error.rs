// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/android_backend_error.h`.
//! That header is in no crate, so its types are ported here, where the
//! password store metrics recorder needs them.

/// `password_manager::AndroidBackendErrorType`. The values are persisted to
/// logs; they must match `PasswordStoreAndroidBackendError` in enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AndroidBackendErrorType {
    Uncategorized = 0,
    /// API was called without a context.
    NoContext = 1,
    /// API was called without an account.
    NoAccount = 2,
    /// Browser profile isn't initialized yet.
    ProfileNotInitialized = 3,
    /// Sync service isn't available yet.
    SyncServiceUnavailable = 4,
    /// API was called with passphrase.
    PassphraseNotSupported = 5,
    /// GMS Core version is not supported.
    GmsVersionNotSupported = 6,
    /// API was successfully called, but returned an error.
    ExternalError = 7,
    /// Task was cleaned-up without a proper response.
    CleanedUpWithoutResponse = 8,
    /// Backend downstream implementation is not available.
    BackendNotAvailable = 9,
    /// Failed to create FacetId to obtain affiliated matches.
    FailedToCreateFacetId = 10,
    /// The job was cancelled because the targeted password storage changed.
    /// This can happen if the user stops syncing passwords or changes accounts.
    CancelledPwdSyncStateChanged = 11,
}

/// `password_manager::AndroidBackendError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AndroidBackendError {
    /// Type of the error returned by the bridge.
    pub r#type: AndroidBackendErrorType,
    /// Numeric error code returned by the GMS Core API, only available if
    /// `type` is `ExternalError`.
    pub api_error_code: Option<i32>,
    /// Numeric connection result status code returned by the GMS Core API,
    /// only available if ConnectionResult was set on the returned exception.
    pub connection_result_code: Option<i32>,
}
