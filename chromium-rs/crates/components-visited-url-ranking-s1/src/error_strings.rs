// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/error_strings.cc`: the error messages of
//! the payments API, in the `payments::errors` namespace of the C++.
//!
//! The text is copied from the C++ source. The `$` in
//! [`SKIP_APP_FOR_PARTIAL_DELEGATION`] is replaced by the caller, as the C++
//! does with `base::ReplaceStringPlaceholders`.

/// `payments::errors::kAnotherUiShowing`.
pub const ANOTHER_UI_SHOWING: &str =
    "Another PaymentRequest UI is already showing in a different tab or window.";
/// `payments::errors::kAppStoreMethodOnlySupportedInTwa`.
pub const APP_STORE_METHOD_ONLY_SUPPORTED_IN_TWA: &str =
    "Payment method https://play.google.com/billing is only supported in Trusted Web Activity.";
/// `payments::errors::kAttemptedInitializationTwice`.
pub const ATTEMPTED_INITIALIZATION_TWICE: &str = "Attempted initialization twice.";
/// `payments::errors::kBrowserWindowTooSmall`.
pub const BROWSER_WINDOW_TOO_SMALL: &str = "Browser window is too small for Payment Request UI.";
/// `payments::errors::kCannotShowInBackgroundTab`.
pub const CANNOT_SHOW_IN_BACKGROUND_TAB: &str =
    "Cannot show PaymentRequest UI in a preview page or a background tab.";
/// `payments::errors::kCannotShowTwice`.
pub const CANNOT_SHOW_TWICE: &str = "Attempted show twice.";
/// `payments::errors::kCannotShowWithoutInit`.
pub const CANNOT_SHOW_WITHOUT_INIT: &str = "Attempted show without initialization.";
/// `payments::errors::kCannotShowWithoutUserActivation`.
pub const CANNOT_SHOW_WITHOUT_USER_ACTIVATION: &str = "PaymentRequest.show() calls after the first (per page load) require either transient user activation or delegated payment request capability.";
/// `payments::errors::kCannotUpdateWithoutInit`.
pub const CANNOT_UPDATE_WITHOUT_INIT: &str = "Attempted updateWith without initialization.";
/// `payments::errors::kCannotUpdateWithoutShow`.
pub const CANNOT_UPDATE_WITHOUT_SHOW: &str = "Attempted updateWith without show.";
/// `payments::errors::kInvalidPaymentDetails`.
pub const INVALID_PAYMENT_DETAILS: &str = "Invalid payment details.";
/// `payments::errors::kInvalidPaymentOptions`.
pub const INVALID_PAYMENT_OPTIONS: &str = "Invalid payment options.";
/// `payments::errors::kInvalidState`.
pub const INVALID_STATE: &str = "Invalid state.";
/// `payments::errors::kMethodDataRequired`.
pub const METHOD_DATA_REQUIRED: &str = "Method data required.";
/// `payments::errors::kMethodNameRequired`.
pub const METHOD_NAME_REQUIRED: &str = "Method name required.";
/// `payments::errors::kMissingDetailsFromPaymentApp`.
pub const MISSING_DETAILS_FROM_PAYMENT_APP: &str =
    "Payment app returned invalid response. Missing field \"details\".";
/// `payments::errors::kMissingMethodNameFromPaymentApp`.
pub const MISSING_METHOD_NAME_FROM_PAYMENT_APP: &str =
    "Payment app returned invalid response. Missing field \"methodName\".";
/// `payments::errors::kNotInASecureOrigin`.
pub const NOT_IN_A_SECURE_ORIGIN: &str = "Not in a secure origin.";
/// `payments::errors::kNoWebContents`.
pub const NO_WEB_CONTENTS: &str =
    "The frame that initiated payment is not associated with any web page.";
/// `payments::errors::kPayerEmailEmpty`.
pub const PAYER_EMAIL_EMPTY: &str =
    "Payment app returned invalid response. Missing field \"payerEmail\".";
/// `payments::errors::kPayerNameEmpty`.
pub const PAYER_NAME_EMPTY: &str =
    "Payment app returned invalid response. Missing field \"payerName\".";
/// `payments::errors::kPayerPhoneEmpty`.
pub const PAYER_PHONE_EMPTY: &str =
    "Payment app returned invalid response. Missing field \"payerPhone\".";
/// `payments::errors::kProhibitedOrigin`.
pub const PROHIBITED_ORIGIN: &str =
    "Only localhost, file://, and cryptographic scheme origins allowed.";
/// `payments::errors::kProhibitedOriginOrInvalidSslExplanation`.
pub const PROHIBITED_ORIGIN_OR_INVALID_SSL_EXPLANATION: &str = "No UI will be shown. CanMakePayment and hasEnrolledInstrument will always return false. Show will be rejected with NotSupportedError.";
/// `payments::errors::kProhibitedSandboxOrOpaqueOrigin`.
pub const PROHIBITED_SANDBOX_OR_OPAQUE_ORIGIN: &str =
    "Sandboxed or opaque origins are not allowed.";
/// `payments::errors::kSecurePaymentConfirmationUpdateWithNotAllowed`.
pub const SECURE_PAYMENT_CONFIRMATION_UPDATE_WITH_NOT_ALLOWED: &str = "Payment details cannot be updated for the \"secure-payment-confirmation\" method while it is showing.";
/// `payments::errors::kShippingAddressInvalid`.
pub const SHIPPING_ADDRESS_INVALID: &str =
    "Payment app returned invalid shipping address in response.";
/// `payments::errors::kShippingOptionEmpty`.
pub const SHIPPING_OPTION_EMPTY: &str =
    "Payment app returned invalid response. Missing field \"shipping option\".";
/// `payments::errors::kShippingOptionIdRequired`.
pub const SHIPPING_OPTION_ID_REQUIRED: &str = "Shipping option identifier required.";
/// `payments::errors::kSkipAppForPartialDelegation`.
pub const SKIP_APP_FOR_PARTIAL_DELEGATION: &str =
    "Skipping $ for not providing all of the requested PaymentOptions.";
/// `payments::errors::kSpcLocaleDoesNotMatch`.
pub const SPC_LOCALE_DOES_NOT_MATCH: &str =
    "None of the supplied locales match the \"secure-payment-confirmation\" locale.";
/// `payments::errors::kSpcUserOptedOut`.
pub const SPC_USER_OPTED_OUT: &str = "User opted out of the process.";
/// `payments::errors::kTotalRequired`.
pub const TOTAL_REQUIRED: &str = "Total required.";
/// `payments::errors::kUserCancelled`.
pub const USER_CANCELLED: &str = "User closed the Payment Request UI.";
/// `payments::errors::kWebAuthnExtensionsNotSupported`.
pub const WEB_AUTHN_EXTENSIONS_NOT_SUPPORTED: &str = "The \"secure-payment-confirmation\" method does not support the provided WebAuthn extension(s).";
/// `payments::errors::kWebAuthnOperationTimedOutOrNotAllowed`.
pub const WEB_AUTHN_OPERATION_TIMED_OUT_OR_NOT_ALLOWED: &str = "The operation either timed out or was not allowed. See: https://www.w3.org/TR/webauthn-2/#sctn-privacy-considerations-client.";

/// Every message, in the order of the C++ file.
pub const ALL: [&str; 36] = [
    ANOTHER_UI_SHOWING,
    APP_STORE_METHOD_ONLY_SUPPORTED_IN_TWA,
    ATTEMPTED_INITIALIZATION_TWICE,
    BROWSER_WINDOW_TOO_SMALL,
    CANNOT_SHOW_IN_BACKGROUND_TAB,
    CANNOT_SHOW_TWICE,
    CANNOT_SHOW_WITHOUT_INIT,
    CANNOT_SHOW_WITHOUT_USER_ACTIVATION,
    CANNOT_UPDATE_WITHOUT_INIT,
    CANNOT_UPDATE_WITHOUT_SHOW,
    INVALID_PAYMENT_DETAILS,
    INVALID_PAYMENT_OPTIONS,
    INVALID_STATE,
    METHOD_DATA_REQUIRED,
    METHOD_NAME_REQUIRED,
    MISSING_DETAILS_FROM_PAYMENT_APP,
    MISSING_METHOD_NAME_FROM_PAYMENT_APP,
    NOT_IN_A_SECURE_ORIGIN,
    NO_WEB_CONTENTS,
    PAYER_EMAIL_EMPTY,
    PAYER_NAME_EMPTY,
    PAYER_PHONE_EMPTY,
    PROHIBITED_ORIGIN,
    PROHIBITED_ORIGIN_OR_INVALID_SSL_EXPLANATION,
    PROHIBITED_SANDBOX_OR_OPAQUE_ORIGIN,
    SECURE_PAYMENT_CONFIRMATION_UPDATE_WITH_NOT_ALLOWED,
    SHIPPING_ADDRESS_INVALID,
    SHIPPING_OPTION_EMPTY,
    SHIPPING_OPTION_ID_REQUIRED,
    SKIP_APP_FOR_PARTIAL_DELEGATION,
    SPC_LOCALE_DOES_NOT_MATCH,
    SPC_USER_OPTED_OUT,
    TOTAL_REQUIRED,
    USER_CANCELLED,
    WEB_AUTHN_EXTENSIONS_NOT_SUPPORTED,
    WEB_AUTHN_OPERATION_TIMED_OUT_OR_NOT_ALLOWED,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_and_ends_match_cpp() {
        assert_eq!(36, ALL.len());
        assert_eq!(ALL.first().copied(), Some(ANOTHER_UI_SHOWING));
        assert_eq!(
            ALL.last().copied(),
            Some(WEB_AUTHN_OPERATION_TIMED_OUT_OR_NOT_ALLOWED)
        );
    }

    #[test]
    fn texts_with_quotes_and_placeholders_match_cpp() {
        assert_eq!(
            MISSING_METHOD_NAME_FROM_PAYMENT_APP,
            "Payment app returned invalid response. Missing field \"methodName\"."
        );
        assert_eq!(
            SKIP_APP_FOR_PARTIAL_DELEGATION,
            "Skipping $ for not providing all of the requested PaymentOptions."
        );
    }
}
