// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/autofill_error_dialog_context.h`
//! and `.cc`.

/// `AutofillErrorDialogType`: the kind of error dialog that is shown. The
/// values are recorded as metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AutofillErrorDialogType {
    /// Error shown when the server returns a temporary error for unmasking a
    /// virtual card.
    VirtualCardTemporaryError = 0,
    /// Error shown when the server returns a permanent error for unmasking a
    /// virtual card.
    VirtualCardPermanentError = 1,
    /// Error shown when the server says that the virtual card being unmasked is
    /// not eligible for the virtual card feature.
    VirtualCardNotEligibleError = 2,
    /// Default value, should never be used.
    TypeUnknown = 3,
    /// Error shown when the server returns a permanent error for unmasking a
    /// masked server card.
    MaskedServerCardRiskBasedUnmaskingPermanentError = 4,
    /// Error shown when the card cannot be verified because Google Payments
    /// servers can't be reached.
    MaskedServerCardRiskBasedUnmaskingNetworkError = 5,
    /// Error shown when the server returns a temporary error for unmasking a
    /// server IBAN.
    MaskedServerIbanUnmaskingTemporaryError = 6,
    /// Error shown when the server returns result for credit card upload as
    /// unsuccessful.
    CreditCardUploadError = 7,
    /// Error shown when the server cannot enroll the virtual card.
    VirtualCardEnrollmentTemporaryError = 8,
    /// Error shown when the server returns a temporary error for unmasking a
    /// runtime retrieval enrolled card.
    CardInfoRetrievalTemporaryError = 9,
    /// Error shown when the server returns a permanent error for unmasking a
    /// runtime retrieval enrolled card.
    CardInfoRetrievalPermanentError = 10,
    /// Error shown when the server returns a temporary error for a BNPL flow.
    BnplTemporaryError = 11,
    /// Error shown when the server returns a permanent error for a BNPL flow.
    BnplPermanentError = 12,
    /// Error shown when BNPL does not support the current currency.
    BnplUnsupportedCurrencyError = 13,
    /// Error shown when the server returns a permanent error for unmasking a
    /// masked server card with FIDO authentication.
    MaskedServerCardFidoUnmaskingPermanentError = 14,
    /// Error shown when the card cannot be verified with FIDO authentication
    /// because Google Payments servers can't be reached.
    MaskedServerCardFidoUnmaskingNetworkError = 15,
}

impl AutofillErrorDialogType {
    /// `kMaxValue`, required for logging histograms.
    pub const MAX_VALUE: Self = Self::MaskedServerCardFidoUnmaskingNetworkError;
}

/// `AutofillErrorDialogContext`: what the error dialog shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutofillErrorDialogContext {
    /// The type of autofill error dialog that will be displayed.
    pub r#type: AutofillErrorDialogType,
    /// Autofill error dialog title returned from the server. Present in
    /// situations where the server returns an error, and wants to display a
    /// detailed title related to the error to the user. This should be
    /// preferred for the title of the autofill error dialog if a value is
    /// present. The language is based on the client's locale.
    pub server_returned_title: Option<String>,
    /// Autofill error dialog description returned from the server. Present in
    /// situations where the server returns an error, and wants to display a
    /// detailed description related to the error to the user. This should be
    /// preferred for the description of the autofill error dialog if a value is
    /// present. The language is based on the client's locale.
    pub server_returned_description: Option<String>,
}

impl Default for AutofillErrorDialogContext {
    fn default() -> Self {
        Self {
            r#type: AutofillErrorDialogType::TypeUnknown,
            server_returned_title: None,
            server_returned_description: None,
        }
    }
}

impl AutofillErrorDialogContext {
    /// A context of the given type, with no server text.
    fn with_type(r#type: AutofillErrorDialogType) -> Self {
        Self {
            r#type,
            ..Self::default()
        }
    }

    /// Returns a context of type `VirtualCardPermanentError` if
    /// `is_permanent_error` is true, and `VirtualCardTemporaryError` if it is
    /// false.
    pub fn with_virtual_card_permanent_or_temporary_error(is_permanent_error: bool) -> Self {
        Self::with_type(if is_permanent_error {
            AutofillErrorDialogType::VirtualCardPermanentError
        } else {
            AutofillErrorDialogType::VirtualCardTemporaryError
        })
    }

    /// Returns a context of type `CardInfoRetrievalPermanentError` if
    /// `is_permanent_error` is true, and `CardInfoRetrievalTemporaryError` if it
    /// is false.
    pub fn with_card_info_retrieval_permanent_or_temporary_error(is_permanent_error: bool) -> Self {
        Self::with_type(if is_permanent_error {
            AutofillErrorDialogType::CardInfoRetrievalPermanentError
        } else {
            AutofillErrorDialogType::CardInfoRetrievalTemporaryError
        })
    }

    /// Returns a context of type `BnplPermanentError` if `is_permanent_error`
    /// is true, and `BnplTemporaryError` if it is false.
    pub fn with_bnpl_permanent_or_temporary_error(is_permanent_error: bool) -> Self {
        Self::with_type(if is_permanent_error {
            AutofillErrorDialogType::BnplPermanentError
        } else {
            AutofillErrorDialogType::BnplTemporaryError
        })
    }

    /// Returns a context for a BNPL unsupported currency error.
    pub fn with_bnpl_unsupported_currency_error() -> Self {
        Self::with_type(AutofillErrorDialogType::BnplUnsupportedCurrencyError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_context_is_unknown_without_server_text() {
        let context = AutofillErrorDialogContext::default();
        assert_eq!(context.r#type, AutofillErrorDialogType::TypeUnknown);
        assert_eq!(context.server_returned_title, None);
        assert_eq!(context.server_returned_description, None);
    }

    #[test]
    fn permanent_or_temporary_picks_the_type() {
        assert_eq!(
            AutofillErrorDialogContext::with_virtual_card_permanent_or_temporary_error(true).r#type,
            AutofillErrorDialogType::VirtualCardPermanentError
        );
        assert_eq!(
            AutofillErrorDialogContext::with_virtual_card_permanent_or_temporary_error(false)
                .r#type,
            AutofillErrorDialogType::VirtualCardTemporaryError
        );
        assert_eq!(
            AutofillErrorDialogContext::with_card_info_retrieval_permanent_or_temporary_error(
                false
            )
            .r#type,
            AutofillErrorDialogType::CardInfoRetrievalTemporaryError
        );
        assert_eq!(
            AutofillErrorDialogContext::with_bnpl_permanent_or_temporary_error(true).r#type,
            AutofillErrorDialogType::BnplPermanentError
        );
        assert_eq!(
            AutofillErrorDialogContext::with_bnpl_unsupported_currency_error().r#type,
            AutofillErrorDialogType::BnplUnsupportedCurrencyError
        );
    }

    #[test]
    fn max_value_is_the_last_number() {
        assert_eq!(AutofillErrorDialogType::MAX_VALUE as i32, 15);
    }
}
