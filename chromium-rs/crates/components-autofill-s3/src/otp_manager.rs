// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/integrators/one_time_tokens/otp_manager.h`.
//!
//! The form and the field are type parameters, because `FormStructure` and
//! `FormFieldData` are not ported in any crate yet.

use components_feature_engagement_s1::one_time_token::OneTimeToken;

/// `OtpManager::GetOtpSuggestionsCallback`.
pub type GetOtpSuggestionsCallback = Box<dyn FnOnce(Vec<OneTimeToken>)>;

/// `OtpManager`: provides the one-time password suggestions of a form.
pub trait OtpManager {
    /// The form, `FormStructure` in C++.
    type Form: ?Sized;
    /// The field, `FormFieldData` in C++.
    type Field: ?Sized;

    /// Invokes `callback` with the OTP value suggestions for `field`. This
    /// function returns previously received OTPs or waits for a pending OTP
    /// retrieval to finish before invoking the callback. This is the UI-facing
    /// function invoked by autofill UI. Concrete implementations of `OtpManager`
    /// should retrieve OTPs already when it becomes clear that the website asks
    /// for an OTP. It should not wait until the user focuses the field.
    fn get_otp_suggestions(
        &self,
        form: &Self::Form,
        field: &Self::Field,
        callback: GetOtpSuggestionsCallback,
    );
}
