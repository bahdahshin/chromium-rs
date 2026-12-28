// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/public/cryptohome_core.h`.
//!
//! The header has only pure virtual methods, so both classes are traits.
//!
//! - `CryptohomeCore::Get()` is a convenience method that returns a global
//!   from `AuthParts`. It is not ported: there is no global in this port.
//! - `AuthPerformer` is not in any crate of this port. The trait takes it as
//!   the associated type [`CryptohomeCore::AuthPerformer`].

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s10::common_types::{AuthAttemptVector, AuthProofToken, BorrowContextCallback};
use chromeos_ash_s16::user_context::UserContext;
use chromeos_ash_s2::auth_factor::AuthFactorRef;

/// `ash::CryptohomeCore::Client`: the callbacks of an AuthSession.
pub trait CryptohomeCoreClient {
    /// `OnCryptohomeAuthSessionStarted`.
    fn on_cryptohome_auth_session_started(&mut self);
    /// `OnAuthSessionStartFailure`.
    fn on_auth_session_start_failure(&mut self);
    /// `OnAuthFactorUpdate`.
    fn on_auth_factor_update(&mut self, factor: AuthFactorRef);
    /// `OnCryptohomeAuthSessionFinished`.
    fn on_cryptohome_auth_session_finished(&mut self);
}

/// `ash::CryptohomeCore`: the operations that cryptohome-based auth factor
/// engines share.
pub trait CryptohomeCore {
    /// `ash::AuthPerformer`, which is not ported.
    type AuthPerformer: ?Sized;

    /// `WaitForService`: `callback` gets whether the service is available.
    fn wait_for_service(&mut self, callback: Box<dyn FnOnce(bool)>);

    /// `StartAuthSession`.
    fn start_auth_session(
        &mut self,
        attempt: &AuthAttemptVector,
        client: &Rc<RefCell<dyn CryptohomeCoreClient>>,
    );

    /// `EndAuthSession`.
    fn end_auth_session(&mut self, client: &Rc<RefCell<dyn CryptohomeCoreClient>>);

    /// `GetAuthPerformer`: `None` where the C++ returns null.
    fn auth_performer(&self) -> Option<&Self::AuthPerformer>;

    /// `GetCurrentContext`: `None` where the C++ returns null.
    fn current_context(&self) -> Option<&UserContext>;

    /// `BorrowContext`. If the context is borrowed now, `callback` is queued
    /// until it is returned.
    fn borrow_context(&mut self, callback: BorrowContextCallback<UserContext>);

    /// `ReturnContext`. If callbacks are queued, the first one takes the context.
    fn return_context(&mut self, context: Box<UserContext>);

    /// `StoreAuthenticationContext`.
    fn store_authentication_context(&mut self) -> AuthProofToken;
}
