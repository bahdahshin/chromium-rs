// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/client_behavior_constants.h`.

/// `ClientBehaviorConstants`: the client behaviors that are active during the
/// outgoing calls to the Payments server.
///
/// The numbers are persisted to the Payments server logs, and the number, not
/// the name, is sent in the JSON request. They must not be renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ClientBehaviorConstants {
    /// Originally used for the AutofillEnableNewSaveCardBubbleUi rollout. It is
    /// now deprecated and should no longer be used.
    UsingFasterAndProtectedUi = 1,
    /// From M114 onwards, this is added to the client_behavior_signals in the
    /// UnmaskCardRequest when a selected suggestion contains the credit card's
    /// metadata (both card art image AND card product name to be shown).
    ShowingCardArtImageAndCardProductName = 2,
    /// Retrieves the correct TOS in the footer for Chrome to offer to save a
    /// card's CVC.
    OfferingToSaveCvc = 3,
    /// The payments server uses the presence of this constant to decide whether
    /// to send a legal message that includes the account email.
    ShowAccountEmailInLegalMessage = 4,
    /// The selected credit card suggestion contained a label with an applicable
    /// credit card benefit.
    ShowingCardBenefits = 5,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_the_ones_sent_to_payments() {
        assert_eq!(ClientBehaviorConstants::UsingFasterAndProtectedUi as i32, 1);
        assert_eq!(ClientBehaviorConstants::OfferingToSaveCvc as i32, 3);
        assert_eq!(ClientBehaviorConstants::ShowingCardBenefits as i32, 5);
    }
}
