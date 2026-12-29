// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/otp_unmask_delegate.h`.

/// `OtpUnmaskDelegate`: receives the events of the OTP unmask prompt.
pub trait OtpUnmaskDelegate {
    /// Called when the user has attempted a verification. Prompt is still
    /// open at this point.
    fn on_unmask_prompt_accepted(&mut self, otp: &str);

    /// Called when the unmask prompt is closed (e.g., cancelled).
    /// `user_closed_dialog` indicates whether the closure was triggered by
    /// user cancellation.
    fn on_unmask_prompt_closed(&mut self, user_closed_dialog: bool);

    /// Called when the user requested a new OTP.
    fn on_new_otp_requested(&mut self);
}
