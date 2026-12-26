// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/unmask_auth_flow_type.h`.

/// `UnmaskAuthFlowType`: the authentication steps that were shown to unmask a
/// card. The values are recorded as metrics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum UnmaskAuthFlowType {
    #[default]
    None = 0,
    /// Only CVC prompt was shown.
    Cvc = 1,
    /// Only WebAuthn prompt was shown.
    Fido = 2,
    /// CVC authentication was required in addition to WebAuthn.
    CvcThenFido = 3,
    /// FIDO authentication failed and fell back to CVC authentication.
    CvcFallbackFromFido = 4,
    /// OTP authentication was offered.
    Otp = 5,
    /// FIDO authentication failed and fell back to OTP authentication.
    OtpFallbackFromFido = 6,
    /// VCN 3DS was the only challenge option returned.
    ThreeDomainSecure = 7,
    /// VCN 3DS was one of the challenge options returned in the challenge
    /// selection dialog, and user selected the 3DS challenge option.
    ThreeDomainSecureConsentAlreadyGiven = 8,
}

impl UnmaskAuthFlowType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ThreeDomainSecureConsentAlreadyGiven;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_value_is_the_last_number() {
        assert_eq!(UnmaskAuthFlowType::MAX_VALUE as i32, 8);
        assert_eq!(UnmaskAuthFlowType::default(), UnmaskAuthFlowType::None);
    }
}
