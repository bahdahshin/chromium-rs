// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_reuse_manager_signin_notifier.h`.
//!
//! The header is only an interface. `PasswordReuseManager` is not ported in any
//! crate, so the trait takes it as the associated type
//! [`PasswordReuseManagerSigninNotifier::PasswordReuseManager`]. The C++ pointer
//! argument is a reference here, which cannot be null.

/// `PasswordReuseManagerSigninNotifier`: notifies the reuse manager about
/// sign-in events. The C++ class has a default constructor and a virtual
/// destructor, which Rust does not need.
pub trait PasswordReuseManagerSigninNotifier {
    /// `PasswordReuseManager`: the object that the notifier informs.
    type PasswordReuseManager: ?Sized;

    /// `SubscribeToSigninEvents(reuse_manager)`.
    fn subscribe_to_signin_events(&mut self, reuse_manager: &Self::PasswordReuseManager);

    /// `UnsubscribeFromSigninEvents()`.
    fn unsubscribe_from_signin_events(&mut self);
}
