// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ui/autofill_tapjacking_protector.h`
//! and `.cc`.
//!
//! The C++ class has only one virtual method, which is pure, so it is a trait.
//! The implementations are in the UI code, which is not in the crates.

/// The kind of authorization that the user must give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthorizationType {
    Payments,
}

/// The result of the authorization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthorizationResult {
    Success,
    Cancelled,
    Unknown,
}

/// `base::OnceCallback<void(AuthorizationResult)>`.
pub type AuthorizationCallback = Box<dyn FnOnce(AuthorizationResult)>;

/// `AutofillTapjackingProtector`: asks the user to authorize an action, so that
/// a malicious page cannot tap the button for them.
pub trait AutofillTapjackingProtector {
    /// Shows the authorization prompt. `callback` runs once with the result.
    fn show(&self, authorization_type: AuthorizationType, callback: AuthorizationCallback);
}
