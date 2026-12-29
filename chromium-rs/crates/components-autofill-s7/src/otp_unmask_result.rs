// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/otp_unmask_result.h`.

/// Used by Payments Autofill components to represent the response result when
/// unmasking a card using OTP.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OtpUnmaskResult {
    /// Default value, should never be used.
    #[default]
    UnknownType = 0,
    /// OTP successfully verified.
    Success = 1,
    /// OTP code expired.
    OtpExpired = 2,
    /// Incorrect OTP entered, user must enter the correct OTP.
    OtpMismatch = 3,
    /// Unretriable failure.
    PermanentFailure = 4,
}

impl OtpUnmaskResult {
    /// `kMaxValue`. Must be updated every time a new enum is added.
    pub const MAX_VALUE: Self = Self::PermanentFailure;
}
