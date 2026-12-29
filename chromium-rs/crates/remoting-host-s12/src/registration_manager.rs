// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/registration_manager.h`.

use remoting_base_s1::http_status::HttpStatus;

/// Called once the sign-in has succeeded or failed (`base::OnceCallback`).
pub type DoneCallback = Box<dyn FnOnce(&HttpStatus)>;

/// Interface for registering the user with signaling service.
pub trait RegistrationManager {
    /// Performs a SignInGaia call for this device. `on_done` is called once it
    /// has successfully signed in or failed to sign in.
    fn sign_in_gaia(&mut self, on_done: DoneCallback);

    /// Clears locally cached registration ID and auth token. The caller will
    /// need to call `sign_in_gaia` again if it needs a new auth token.
    fn sign_out(&mut self);

    fn is_signed_in(&self) -> bool;

    /// Returns an empty string if the user has not been signed in.
    fn get_registration_id(&self) -> String;

    fn get_ftl_auth_token(&self) -> String;
}
