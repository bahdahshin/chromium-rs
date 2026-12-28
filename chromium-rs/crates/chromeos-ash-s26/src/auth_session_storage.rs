// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/public/auth_session_storage.h`.
//!
//! The header has only pure virtual methods, so both classes are traits.
//!
//! - `AuthSessionStorage::Get()` is a convenience method that returns a global
//!   from `AuthParts`. It is not ported: there is no global in this port.
//! - The `base::Location` argument of `BorrowForTests` and `BorrowAsync` is
//!   left out, since it is only used for tracing.

use chromeos_ash_s10::common_types::{AuthProofToken, BorrowContextCallback};
use chromeos_ash_s16::user_context::UserContext;

/// `ash::AuthSessionStorage::InvalidationCallback`.
pub type InvalidationCallback = Box<dyn FnOnce()>;

/// `ash::ScopedSessionRefresher`: while it exists, the authenticated session
/// of its token does not expire by timeout. Dropping it ends that.
pub trait ScopedSessionRefresher {}

/// `ash::AuthSessionStorage`: stores and manages the lifetime of an
/// authenticated `UserContext`.
pub trait AuthSessionStorage {
    /// `Store`: takes ownership of `context`, and returns a token that can be
    /// passed between components.
    fn store(&mut self, context: Box<UserContext>) -> AuthProofToken;

    /// `IsValid`: whether `token` exists and has not expired.
    fn is_valid(&mut self, token: &AuthProofToken) -> bool;

    /// `BorrowForTests`: takes the context out of the storage.
    fn borrow_for_tests(&mut self, token: &AuthProofToken) -> Option<Box<UserContext>>;

    /// `BorrowAsync`. A borrowed context stays valid. If it is borrowed when
    /// this is called, `callback` runs once it is returned. It may run with
    /// `None` if the context becomes invalid before that.
    fn borrow_async(
        &mut self,
        token: &AuthProofToken,
        callback: BorrowContextCallback<UserContext>,
    );

    /// `Withdraw`: takes the context out of the storage for good, which makes
    /// `token` invalid. Same callback rules as [`borrow_async`](Self::borrow_async).
    /// There can be only one withdraw at a time: a parallel one is not allowed.
    fn withdraw(&mut self, token: &AuthProofToken, callback: BorrowContextCallback<UserContext>);

    /// `Peek`: a look at the stored context. The reference is valid only
    /// within the same UI event.
    fn peek(&mut self, token: &AuthProofToken) -> Option<&UserContext>;

    /// `Return`: gives a borrowed context back to the storage.
    fn return_context(&mut self, token: &AuthProofToken, context: Box<UserContext>);

    /// `Invalidate`: cleans up the context and its cryptohome AuthSession.
    /// A context that is borrowed now is invalidated when it is returned.
    fn invalidate(&mut self, token: &AuthProofToken, on_invalidated: Option<InvalidationCallback>);

    /// `KeepAlive`: the authenticated session of `token` does not expire while
    /// the returned refresher exists.
    fn keep_alive(&mut self, token: &AuthProofToken) -> Box<dyn ScopedSessionRefresher>;

    /// `CheckHasKeepAliveForTesting`.
    fn check_has_keep_alive_for_testing(&self, token: &AuthProofToken) -> bool;
}
