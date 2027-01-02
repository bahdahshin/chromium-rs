// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/one_time_tokens/core/browser/one_time_token_retrieval_error.{h,cc}`.
//!
//! The C++ `operator<<` writes the name of each value. [`std::fmt::Display`]
//! writes the same names. A Rust enum has no value outside its variants, so
//! the C++ fallback that writes the number is not needed.

use std::fmt;

/// `OneTimeTokenRetrievalError`: why a one-time token could not be retrieved.
/// The values are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OneTimeTokenRetrievalError {
    Unknown = 0,
    // The following map to SmsOtpRetrievalApiError.
    SmsOtpBackendError = 1,
    SmsOtpBackendTimeout = 2,
    SmsOtpBackendPlatformNotSupported = 3,
    SmsOtpBackendApiNotAvailable = 4,
    SmsOtpBackendUserPermissionRequired = 5,
    SmsOtpGmscoreVersionNotSupported = 6,
    /// For when the initialization of the Android SMS OTP backend fails.
    SmsOtpBackendInitializationFailed = 7,
    GmailOtpBackendAuthError = 8,
    GmailOtpBackendNetworkError = 9,
    GmailOtpBackendInvalidResponse = 10,
    SmsOtpUnknown = 11,
    GmailOtpUnknown = 12,
    GmailOtpBackendApiNotAvailable = 13,
    GmailOtpBackendInitializationFailed = 14,
    GmailOtpBackendSmartFeaturesInGmailConsentRequired = 15,
    GmailOtpBackendSmartFeaturesInOtherGoogleProductsConsentRequired = 16,
    GmailOtpBackendDmaCrossProductSharingConsentRequired = 17,
    GmailOtpBackendBadMessageReference = 18,
    GmailOtpBackendMessageIdNotFound = 19,
    GmailOtpBackendWrongTokenTypeRequested = 20,
    GmailOtpBackendOneTimeTokenExpired = 21,
    GmailOtpBackendOtpAttributeNotFound = 22,
    GmailOtpBackendServerError = 23,
    SubscriptionExpired = 24,
    GmailOtpBackendMessageAuthenticationFailed = 25,
    /// The subscription timed out after at least one token delivered by the
    /// subscription was rejected for a sender-domain mismatch. Subscription
    /// delivery can include emails received up to 3 minutes before the request.
    GmailOtpSenderDomainMismatch = 26,
}

impl OneTimeTokenRetrievalError {
    /// `kMaxValue`: the last value.
    pub const MAX_VALUE: Self = Self::GmailOtpSenderDomainMismatch;

    /// The name of the value, as the C++ `operator<<` writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Unknown => "kUnknown",
            Self::SmsOtpBackendError => "kSmsOtpBackendError",
            Self::SmsOtpBackendTimeout => "kSmsOtpBackendTimeout",
            Self::SmsOtpBackendPlatformNotSupported => "kSmsOtpBackendPlatformNotSupported",
            Self::SmsOtpBackendApiNotAvailable => "kSmsOtpBackendApiNotAvailable",
            Self::SmsOtpBackendUserPermissionRequired => "kSmsOtpBackendUserPermissionRequired",
            Self::SmsOtpGmscoreVersionNotSupported => "kSmsOtpGmscoreVersionNotSupported",
            Self::SmsOtpBackendInitializationFailed => "kSmsOtpBackendInitializationFailed",
            Self::GmailOtpBackendAuthError => "kGmailOtpBackendAuthError",
            Self::GmailOtpBackendNetworkError => "kGmailOtpBackendNetworkError",
            Self::GmailOtpBackendInvalidResponse => "kGmailOtpBackendInvalidResponse",
            Self::SmsOtpUnknown => "kSmsOtpUnknown",
            Self::GmailOtpUnknown => "kGmailOtpUnknown",
            Self::GmailOtpBackendApiNotAvailable => "kGmailOtpBackendApiNotAvailable",
            Self::GmailOtpBackendInitializationFailed => "kGmailOtpBackendInitializationFailed",
            Self::GmailOtpBackendSmartFeaturesInGmailConsentRequired => {
                "kGmailOtpBackendSmartFeaturesInGmailConsentRequired"
            }
            Self::GmailOtpBackendSmartFeaturesInOtherGoogleProductsConsentRequired => {
                "kGmailOtpBackendSmartFeaturesInOtherGoogleProductsConsentRequired"
            }
            Self::GmailOtpBackendDmaCrossProductSharingConsentRequired => {
                "kGmailOtpBackendDmaCrossProductSharingConsentRequired"
            }
            Self::GmailOtpBackendBadMessageReference => "kGmailOtpBackendBadMessageReference",
            Self::GmailOtpBackendMessageIdNotFound => "kGmailOtpBackendMessageIdNotFound",
            Self::GmailOtpBackendWrongTokenTypeRequested => {
                "kGmailOtpBackendWrongTokenTypeRequested"
            }
            Self::GmailOtpBackendOneTimeTokenExpired => "kGmailOtpBackendOneTimeTokenExpired",
            Self::GmailOtpBackendOtpAttributeNotFound => "kGmailOtpBackendOtpAttributeNotFound",
            Self::GmailOtpBackendServerError => "kGmailOtpBackendServerError",
            Self::SubscriptionExpired => "kSubscriptionExpired",
            Self::GmailOtpBackendMessageAuthenticationFailed => {
                "kGmailOtpBackendMessageAuthenticationFailed"
            }
            Self::GmailOtpSenderDomainMismatch => "kGmailOtpSenderDomainMismatch",
        }
    }
}

/// `operator<<(std::ostream&, OneTimeTokenRetrievalError)`: writes the name.
impl fmt::Display for OneTimeTokenRetrievalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_names() {
        assert_eq!(OneTimeTokenRetrievalError::Unknown.to_string(), "kUnknown");
        assert_eq!(
            OneTimeTokenRetrievalError::SmsOtpBackendTimeout.to_string(),
            "kSmsOtpBackendTimeout"
        );
        assert_eq!(
            OneTimeTokenRetrievalError::GmailOtpBackendSmartFeaturesInOtherGoogleProductsConsentRequired
                .to_string(),
            "kGmailOtpBackendSmartFeaturesInOtherGoogleProductsConsentRequired"
        );
        assert_eq!(
            OneTimeTokenRetrievalError::GmailOtpSenderDomainMismatch.to_string(),
            "kGmailOtpSenderDomainMismatch"
        );
    }

    #[test]
    fn max_value_is_the_last_value() {
        assert_eq!(OneTimeTokenRetrievalError::MAX_VALUE as i32, 26);
        assert_eq!(OneTimeTokenRetrievalError::Unknown as i32, 0);
        assert_eq!(OneTimeTokenRetrievalError::SubscriptionExpired as i32, 24);
    }

    #[test]
    fn names_are_unique() {
        let all = [
            OneTimeTokenRetrievalError::Unknown,
            OneTimeTokenRetrievalError::SmsOtpBackendError,
            OneTimeTokenRetrievalError::SmsOtpBackendTimeout,
            OneTimeTokenRetrievalError::SmsOtpBackendPlatformNotSupported,
            OneTimeTokenRetrievalError::SmsOtpBackendApiNotAvailable,
            OneTimeTokenRetrievalError::SmsOtpBackendUserPermissionRequired,
            OneTimeTokenRetrievalError::SmsOtpGmscoreVersionNotSupported,
            OneTimeTokenRetrievalError::SmsOtpBackendInitializationFailed,
            OneTimeTokenRetrievalError::GmailOtpBackendAuthError,
            OneTimeTokenRetrievalError::GmailOtpBackendNetworkError,
            OneTimeTokenRetrievalError::GmailOtpBackendInvalidResponse,
            OneTimeTokenRetrievalError::SmsOtpUnknown,
            OneTimeTokenRetrievalError::GmailOtpUnknown,
            OneTimeTokenRetrievalError::GmailOtpBackendApiNotAvailable,
            OneTimeTokenRetrievalError::GmailOtpBackendInitializationFailed,
            OneTimeTokenRetrievalError::GmailOtpBackendSmartFeaturesInGmailConsentRequired,
            OneTimeTokenRetrievalError::GmailOtpBackendSmartFeaturesInOtherGoogleProductsConsentRequired,
            OneTimeTokenRetrievalError::GmailOtpBackendDmaCrossProductSharingConsentRequired,
            OneTimeTokenRetrievalError::GmailOtpBackendBadMessageReference,
            OneTimeTokenRetrievalError::GmailOtpBackendMessageIdNotFound,
            OneTimeTokenRetrievalError::GmailOtpBackendWrongTokenTypeRequested,
            OneTimeTokenRetrievalError::GmailOtpBackendOneTimeTokenExpired,
            OneTimeTokenRetrievalError::GmailOtpBackendOtpAttributeNotFound,
            OneTimeTokenRetrievalError::GmailOtpBackendServerError,
            OneTimeTokenRetrievalError::SubscriptionExpired,
            OneTimeTokenRetrievalError::GmailOtpBackendMessageAuthenticationFailed,
            OneTimeTokenRetrievalError::GmailOtpSenderDomainMismatch,
        ];
        for (index, error) in all.iter().enumerate() {
            assert_eq!(*error as usize, index);
        }
        let mut names: Vec<&str> = all.iter().map(|error| error.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len());
    }
}
