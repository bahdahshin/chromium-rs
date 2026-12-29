// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/impl/request/token_based_auth_request.{h,cc}`.
//!
//! The C++ constructor does not take the storage. Its `CompleteAuthAttempt`
//! reads `AuthSessionStorage::Get()`, a global that this port does not have, so
//! the storage is passed to [`TokenBasedAuthRequest::new`].

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s10::common_types::AuthProofToken;
use chromeos_ash_s16::user_context::UserContext;
use chromeos_ash_s2::cryptohome_constants::AUTHSESSION_INITIAL_LIFETIME;
use chromeos_ash_s26::auth_session_storage::AuthSessionStorage;
use chromeos_ash_s32::auth_request::AuthResult;
use chromium_base::time::TimeDelta;

/// `TokenBasedAuthRequest::AuthCompletionCallback`: gets whether the attempt
/// succeeded, the token and the timeout.
pub type AuthCompletionCallback = Box<dyn FnOnce(bool, AuthProofToken, TimeDelta)>;

/// `ash::TokenBasedAuthRequest`: an `AuthRequest` whose outcome is a token.
pub struct TokenBasedAuthRequest {
    /// `on_auth_complete_`. It is taken when the attempt completes, so a second
    /// completion fails the `CHECK`.
    on_auth_complete: Option<AuthCompletionCallback>,
    /// The storage that keeps the authenticated `UserContext`s.
    storage: Rc<RefCell<dyn AuthSessionStorage>>,
}

impl TokenBasedAuthRequest {
    /// `TokenBasedAuthRequest(on_auth_complete)`, with the storage that the
    /// C++ reads from `AuthSessionStorage::Get()`.
    pub fn new(
        on_auth_complete: AuthCompletionCallback,
        storage: Rc<RefCell<dyn AuthSessionStorage>>,
    ) -> Self {
        TokenBasedAuthRequest {
            on_auth_complete: Some(on_auth_complete),
            storage,
        }
    }

    /// `CompleteAuthAttempt`: runs the callback with the outcome.
    ///
    /// # Panics
    ///
    /// Panics if the callback has already run (`CHECK`), or if `success` is
    /// true and there is no `UserContext` (`CHECK`).
    pub fn complete_auth_attempt(&mut self, user_context: Option<Box<UserContext>>, success: bool) {
        let callback = self
            .on_auth_complete
            .take()
            .expect("CompleteAuthAttempt ran after the callback");
        if success {
            // A user_context should always be present on logical success.
            let user_context = user_context.expect("a user context is present on logical success");
            let timeout: TimeDelta = AUTHSESSION_INITIAL_LIFETIME;
            // Only generate a real token if we have a UserContext from a
            // successful authentication that established a cryptohome session
            // (i.e., has a non-null lifetime). Otherwise, for logical success
            // without a real auth session, no token is generated.
            let token = if !user_context.get_session_lifetime().is_null() {
                self.storage.borrow_mut().store(user_context)
            } else {
                String::new()
            };
            callback(true, token, timeout);
            return;
        }
        callback(false, String::new(), TimeDelta::default());
    }
}

impl TokenBasedAuthRequest {
    /// `NotifyAuthResult`: completes the attempt. Only `AuthResult::Success`
    /// is a success. The C++ class is abstract in `AuthRequest`, so this is not
    /// an `AuthRequest` impl. Subclasses forward to it.
    pub fn notify_auth_result(
        &mut self,
        user_context: Option<Box<UserContext>>,
        result: AuthResult,
    ) {
        self.complete_auth_attempt(user_context, result == AuthResult::Success);
    }
}
