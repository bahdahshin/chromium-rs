// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/auth/active_session_auth_controller.h` and `.cc`: the
//! controller of the standalone authentication widget of an active session.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s10::common_types::AuthProofToken;
use chromeos_ash_s32::auth_request::AuthRequest;
use chromium_base::time::TimeDelta;

use crate::singleton::{self, Registration};

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn ActiveSessionAuthController>>> =
        const { RefCell::new(None) };
}

/// `ash::ActiveSessionFingerprintClient`. It manages the biometrics daemon and
/// handles fingerprint scan events. Its methods are outside this slice, so only
/// the type is here.
pub trait ActiveSessionFingerprintClient {}

/// `ash::ActiveSessionAuthController::AuthCompletionCallback`.
pub type AuthCompletionCallback = Box<dyn FnOnce(bool, &AuthProofToken, TimeDelta)>;

/// `ash::ActiveSessionAuthController`.
pub trait ActiveSessionAuthController {
    /// Shows a standalone authentication widget for `auth_request`. Returns
    /// whether opening the widget was successful. It fails if another widget is
    /// already opened.
    fn show_auth_dialog(&self, auth_request: Box<dyn AuthRequest>) -> bool;

    /// Returns whether the widget is shown.
    fn is_shown(&self) -> bool;

    /// Sets the fingerprint client. `None` clears it.
    fn set_fingerprint_client(&self, fp_client: Option<&dyn ActiveSessionFingerprintClient>);
}

impl dyn ActiveSessionAuthController {
    /// `ActiveSessionAuthController::Get()`: the controller of this thread, if
    /// one is registered.
    pub fn get() -> Option<Rc<dyn ActiveSessionAuthController>> {
        singleton::current(&INSTANCE)
    }
}

/// Registers `controller` as the singleton of this thread, as the C++
/// constructor does. Dropping the result unregisters it.
///
/// # Panics
///
/// Panics if another controller of this thread is still registered.
pub fn register(
    controller: &Rc<dyn ActiveSessionAuthController>,
) -> Registration<dyn ActiveSessionAuthController> {
    singleton::register(&INSTANCE, controller)
}
