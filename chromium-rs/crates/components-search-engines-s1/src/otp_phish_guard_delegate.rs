// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `OtpPhishGuardDelegate`, from
//! `components/autofill/core/browser/integrators/one_time_tokens/otp_phish_guard_delegate.h`.

use components_autofill_s3::unique_ids::LocalFrameToken;

use crate::otp_types::OneTimeTokensPhishGuardVerdict;

/// `OtpPhishGuardDelegate::VerdictCallback`: a callback that gets the verdict.
pub type VerdictCallback = Box<dyn FnOnce(OneTimeTokensPhishGuardVerdict)>;

/// `OtpPhishGuardDelegate`: checks whether a frame is safe from phishing before
/// an OTP is unmasked.
pub trait OtpPhishGuardDelegate {
    /// `StartOtpPhishGuardCheck(frame_to_fill, callback)`: checks the frame.
    /// `callback` is never run with `kUnknown` or `kTimedOut`, which callers use
    /// when there is no delegate or the check times out.
    fn start_otp_phish_guard_check(
        &mut self,
        frame_to_fill: LocalFrameToken,
        callback: VerdictCallback,
    );
}
