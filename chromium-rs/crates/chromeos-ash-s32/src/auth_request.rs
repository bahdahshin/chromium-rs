// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/public/request/auth_request.h`.

use chromeos_ash_s1::auth_session_intent::AuthSessionIntent;
use chromeos_ash_s16::user_context::UserContext;

/// `AuthRequest::Reason`: the client that asked for the authentication. The
/// values are used in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Chrome password manager.
    PasswordManager = 0,
    /// ChromeOS settings.
    Settings = 1,
    /// WebAuthN.
    WebAuthN = 2,
    /// Payments autofill.
    PaymentsAutofill = 3,
}

/// `AuthRequest::AuthResult`: the outcome of an authentication attempt. The
/// values are used in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthResult {
    Success = 0,
    AuthFailed = 1,
    /// No authentication factors are configured or available.
    AuthNotAvailable = 2,
    /// An unexpected system error occurred.
    SystemError = 3,
}

/// `ash::AuthRequest`: a request for an authentication, and the place where
/// its outcome goes.
pub trait AuthRequest {
    /// Notifies clients of the authentication flow's outcome.
    ///
    /// The `user_context` is `Some` for `Success` and `AuthNotAvailable`, and
    /// `None` for `AuthFailed` and `SystemError`.
    fn notify_auth_result(&mut self, user_context: Option<Box<UserContext>>, result: AuthResult);

    /// The cryptohome-level intent of the authentication, such as decrypt,
    /// verify only or WebAuthN. Differs from [`Self::get_auth_reason`].
    fn get_auth_session_intent(&self) -> AuthSessionIntent;

    /// The client that asked for the authentication.
    fn get_auth_reason(&self) -> Reason;

    /// The text under the dialog's title bar, as UTF-16 units.
    fn get_description(&self) -> Vec<u16>;
}
