// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/webauthn_callback_types.h`.

/// `WebauthnDialogCallbackType`: which button of a WebAuthn dialog was clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum WebauthnDialogCallbackType {
    /// Invoked when the OK button in the Webauthn offer dialog is clicked.
    OfferAccepted = 0,
    /// Invoked when the cancel button in the Webauthn offer dialog is clicked.
    OfferCancelled = 1,
    /// Invoked when the cancel button in the Webauthn verify pending dialog is
    /// clicked.
    VerificationCancelled = 2,
}

impl WebauthnDialogCallbackType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::VerificationCancelled;
}
