// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/one_time_tokens/core/browser/email_one_time_token_fetch_error_converter.h`
//! and `.cc`.
//!
//! The `FetchEmailOneTimeTokenErrorDetails` proto is not in `chromium-proto`.
//! Its reason codes are taken as [`EmailOneTimeTokenReasonCode`], with the
//! names of the C++ enum. The error details message is taken as the list
//! of its reason codes, in order.

use components_speech_s1::one_time_token_retrieval_error::OneTimeTokenRetrievalError;

/// `FetchEmailOneTimeTokenErrorDetails::ReasonCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmailOneTimeTokenReasonCode {
    SmartFeaturesInGmailConsentIsRequired,
    SmartFeaturesInOtherGoogleProductsConsentIsRequired,
    DmaCrossProductSharingConsentIsRequired,
    BadMessageReference,
    WrongTokenTypeRequested,
    MessageIdNotFound,
    OtpAttributeNotFound,
    OneTimeTokenExpired,
    MessageAuthenticationFailed,
    ReasonCodeUnspecified,
}

/// `ConvertEmailOneTimeTokenFetchErrorReason`.
///
/// The C++ `default:` case and `REASON_CODE_UNSPECIFIED` both give
/// `kGmailOtpBackendServerError`.
pub fn convert_email_one_time_token_fetch_error_reason(
    reason_code: EmailOneTimeTokenReasonCode,
) -> OneTimeTokenRetrievalError {
    use EmailOneTimeTokenReasonCode as Reason;
    match reason_code {
        Reason::SmartFeaturesInGmailConsentIsRequired => {
            OneTimeTokenRetrievalError::GmailOtpBackendSmartFeaturesInGmailConsentRequired
        }
        Reason::SmartFeaturesInOtherGoogleProductsConsentIsRequired => {
            OneTimeTokenRetrievalError::GmailOtpBackendSmartFeaturesInOtherGoogleProductsConsentRequired
        }
        Reason::DmaCrossProductSharingConsentIsRequired => {
            OneTimeTokenRetrievalError::GmailOtpBackendDmaCrossProductSharingConsentRequired
        }
        Reason::BadMessageReference => OneTimeTokenRetrievalError::GmailOtpBackendBadMessageReference,
        Reason::WrongTokenTypeRequested => {
            OneTimeTokenRetrievalError::GmailOtpBackendWrongTokenTypeRequested
        }
        Reason::MessageIdNotFound => OneTimeTokenRetrievalError::GmailOtpBackendMessageIdNotFound,
        Reason::OtpAttributeNotFound => OneTimeTokenRetrievalError::GmailOtpBackendOtpAttributeNotFound,
        Reason::OneTimeTokenExpired => OneTimeTokenRetrievalError::GmailOtpBackendOneTimeTokenExpired,
        Reason::MessageAuthenticationFailed => {
            OneTimeTokenRetrievalError::GmailOtpBackendMessageAuthenticationFailed
        }
        Reason::ReasonCodeUnspecified => OneTimeTokenRetrievalError::GmailOtpBackendServerError,
    }
}

/// `ConvertEmailOneTimeTokenFetchErrorDetails`: the first reason code that
/// maps to a granular error, or `kGmailOtpBackendServerError` when there are
/// no reason codes or all of them map to it.
pub fn convert_email_one_time_token_fetch_error_details(
    reason_codes: &[EmailOneTimeTokenReasonCode],
) -> OneTimeTokenRetrievalError {
    if reason_codes.is_empty() {
        // No reason codes provided. Falling back to kGmailOtpBackendServerError.
        return OneTimeTokenRetrievalError::GmailOtpBackendServerError;
    }
    // Iterate and find the first error that is not the fallback ServerError.
    // If all are ServerError, return ServerError.
    for &reason in reason_codes {
        let error = convert_email_one_time_token_fetch_error_reason(reason);
        if error != OneTimeTokenRetrievalError::GmailOtpBackendServerError {
            return error;
        }
    }
    OneTimeTokenRetrievalError::GmailOtpBackendServerError
}

#[cfg(test)]
mod tests {
    use super::*;
    use EmailOneTimeTokenReasonCode as Reason;

    #[test]
    fn convert_reason() {
        let cases = [
            (Reason::SmartFeaturesInGmailConsentIsRequired, OneTimeTokenRetrievalError::GmailOtpBackendSmartFeaturesInGmailConsentRequired),
            (Reason::SmartFeaturesInOtherGoogleProductsConsentIsRequired, OneTimeTokenRetrievalError::GmailOtpBackendSmartFeaturesInOtherGoogleProductsConsentRequired),
            (Reason::DmaCrossProductSharingConsentIsRequired, OneTimeTokenRetrievalError::GmailOtpBackendDmaCrossProductSharingConsentRequired),
            (Reason::BadMessageReference, OneTimeTokenRetrievalError::GmailOtpBackendBadMessageReference),
            (Reason::WrongTokenTypeRequested, OneTimeTokenRetrievalError::GmailOtpBackendWrongTokenTypeRequested),
            (Reason::MessageIdNotFound, OneTimeTokenRetrievalError::GmailOtpBackendMessageIdNotFound),
            (Reason::OtpAttributeNotFound, OneTimeTokenRetrievalError::GmailOtpBackendOtpAttributeNotFound),
            (Reason::OneTimeTokenExpired, OneTimeTokenRetrievalError::GmailOtpBackendOneTimeTokenExpired),
            (Reason::MessageAuthenticationFailed, OneTimeTokenRetrievalError::GmailOtpBackendMessageAuthenticationFailed),
            (Reason::ReasonCodeUnspecified, OneTimeTokenRetrievalError::GmailOtpBackendServerError),
        ];
        for (reason, expected) in cases {
            assert_eq!(
                convert_email_one_time_token_fetch_error_reason(reason),
                expected
            );
        }
    }

    #[test]
    fn convert_details_empty() {
        assert_eq!(
            convert_email_one_time_token_fetch_error_details(&[]),
            OneTimeTokenRetrievalError::GmailOtpBackendServerError
        );
    }

    #[test]
    fn convert_details_single() {
        assert_eq!(
            convert_email_one_time_token_fetch_error_details(&[
                Reason::SmartFeaturesInGmailConsentIsRequired
            ]),
            OneTimeTokenRetrievalError::GmailOtpBackendSmartFeaturesInGmailConsentRequired
        );
    }

    #[test]
    fn convert_details_multiple() {
        // First is unspecified (fallback), second is consent. Should return consent.
        assert_eq!(
            convert_email_one_time_token_fetch_error_details(&[
                Reason::ReasonCodeUnspecified,
                Reason::SmartFeaturesInGmailConsentIsRequired,
            ]),
            OneTimeTokenRetrievalError::GmailOtpBackendSmartFeaturesInGmailConsentRequired
        );
    }

    #[test]
    fn convert_details_multiple_all_fallback() {
        assert_eq!(
            convert_email_one_time_token_fetch_error_details(&[
                Reason::ReasonCodeUnspecified,
                Reason::ReasonCodeUnspecified,
            ]),
            OneTimeTokenRetrievalError::GmailOtpBackendServerError
        );
    }
}
