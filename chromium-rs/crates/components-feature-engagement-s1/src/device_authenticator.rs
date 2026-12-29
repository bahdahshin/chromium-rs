// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Biometric authentication, from
//! `components/device_reauth/device_authenticator.h` and `.cc`.
//!
//! The C++ `GetBiometricAvailabilityStatus()` exists only on Android, so it is
//! not here.

use chromium_base::time::TimeDelta;

use crate::device_reauth_metrics_util::DeviceAuthSource;

/// `DeviceAuthParams`: the settings for one device authenticator. The C++ class
/// only holds the three values and returns them, so they are public fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceAuthParams {
    /// How long a successful authentication stays valid.
    pub auth_validity_period: TimeDelta,
    /// The place where the reauthentication was requested from.
    pub source: DeviceAuthSource,
    /// The histogram of the results. It should be compatible with `ReauthResult`.
    /// The empty string means no histogram, as the C++ default does.
    pub auth_result_histogram: String,
}

impl DeviceAuthParams {
    /// `DeviceAuthParams::DeviceAuthParams`. The C++ default histogram name is
    /// the empty string, which callers pass as `String::new()`.
    pub fn new(
        auth_validity_period: TimeDelta,
        source: DeviceAuthSource,
        auth_result_histogram: String,
    ) -> Self {
        Self {
            auth_validity_period,
            source,
            auth_result_histogram,
        }
    }
}

/// `DeviceAuthenticator::AuthenticateCallback`: called with whether the user
/// authenticated.
pub type AuthenticateCallback = Box<dyn FnOnce(bool)>;

/// `DeviceAuthenticator`: asks the user to authenticate before credentials are
/// shared with a website.
pub trait DeviceAuthenticator {
    /// Deprecated in C++: use `DeviceAuthAvailabilityChecker`. Returns whether
    /// biometrics are available for the device.
    fn can_authenticate_with_biometrics(&mut self) -> bool;
    /// Deprecated in C++: use `DeviceAuthAvailabilityChecker`. Returns whether
    /// biometrics or the screen lock are available for the device.
    fn can_authenticate_with_biometric_or_screen_lock(&mut self) -> bool;
    /// Asks the user to authenticate. `callback` is called when the flow
    /// returns with the result. `message` is shown to the user. On Android it is
    /// not used, and can be empty.
    fn authenticate_with_message(&mut self, message: &[u16], callback: AuthenticateCallback);
    /// Cancels an authentication in progress, if the filling surface that asked
    /// for it is the one that is asking now. The callback of that authentication
    /// is then called with `false`.
    fn cancel(&mut self);
}
