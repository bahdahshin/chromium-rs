// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/bnpl_strategy.{h,cc}`.
//!
//! [`BnplStrategy`] is the interface of the C++ class. Its methods have the
//! `NOTREACHED()` bodies of the C++ as defaults, so that each platform
//! implementation overrides the methods it uses.

use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;

/// `BnplStrategy::SuggestionsShownNextAction`: the next step that the
/// BnplManager should take after the user has been shown a payment method
/// autofill suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum SuggestionsShownNextAction {
    /// The flow should check if a BNPL suggestion is currently being shown.
    /// If it isn't, then run the update suggestions barrier callback.
    NotifyUpdateCallbackOfSuggestionsShownResponse = 0,
    /// The flow does not need to run the update suggestions barrier callback.
    SkipNotifyingUpdateCallbackOfSuggestionsShownResponse = 1,
}

impl SuggestionsShownNextAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SkipNotifyingUpdateCallbackOfSuggestionsShownResponse;
}

/// `BnplStrategy::UserDecisionToUseBnplNextAction`: the next step after the
/// user has decided to use BNPL.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum UserDecisionToUseBnplNextAction {
    /// The flow should show the Select BNPL Issuer UI.
    ShowSelectBnplIssuerUiForDesktop = 0,
    /// The flow should check if amount extraction has finished extracting the
    /// checkout amount from the webpage. If complete, show the BNPL selection
    /// screen. Otherwise, show the progress screen.
    CheckAmountExtractionBeforeContinuingFlowForAndroid = 1,
    /// The flow logic will handle the next step, nothing needs to be done and
    /// the UI does not need to be notified of anything.
    DoNothing = 2,
}

impl UserDecisionToUseBnplNextAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DoNothing;
}

/// `BnplStrategy::BnplAmountExtractionReturnedNextAction`: the next step after
/// amount extraction returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum BnplAmountExtractionReturnedNextAction {
    /// Run the update suggestions barrier callback.
    NotifyUpdateCallbackOfAmountExtractionReturnedResponse = 0,
    /// Notify the UI to update accordingly based on the amount extraction
    /// response.
    NotifyUiOfAmountExtractionReturnedResponse = 1,
}

impl BnplAmountExtractionReturnedNextAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NotifyUiOfAmountExtractionReturnedResponse;
}

/// `BnplStrategy::BeforeSwitchingViewAction`: the step that the BnplManager
/// should take before switching to the next view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum BeforeSwitchingViewAction {
    /// The UI code should handle the switching. BnplManager will continue to
    /// show the next view directly.
    DoNothing = 0,
    /// Close the current view before showing the next one.
    CloseCurrentUi = 1,
}

impl BeforeSwitchingViewAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::CloseCurrentUi;
}

/// `BnplStrategy::BnplAiBasedAmountExtractionReturnedNextAction`: the next step
/// after AI-based amount extraction returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum BnplAiBasedAmountExtractionReturnedNextAction {
    /// Replaces the loading throbber with issuer suggestions.
    ReplaceLoadingThrobberWithIssuerSuggestionsOnDesktop = 0,
    /// Show the issuer selection screen.
    SwitchToIssuerSelectionScreenOnAndroid = 1,
}

impl BnplAiBasedAmountExtractionReturnedNextAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SwitchToIssuerSelectionScreenOnAndroid;
}

/// `BnplStrategy::UiDismissalAction`: the action to take to dismiss the active
/// BNPL UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum UiDismissalAction {
    /// Dismiss the suggestions popup/accessory.
    HideSuggestions = 0,
    /// Dismiss the explicit BNPL UI (dialog or sheet) via the delegate.
    RemoveBnplUi = 1,
}

impl UiDismissalAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::RemoveBnplUi;
}

/// `BnplStrategy::UserDecisionToUseSavedCardsNextAction`: the action to take
/// when the user decides to use saved cards / Pay Now tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum UserDecisionToUseSavedCardsNextAction {
    /// Desktop: Update inline popup items / throbbers in the autofill dropdown.
    UpdateDesktopPopupSuggestions = 0,
    /// Android: Clear/reset selected issuer choice or flow state for tabbed
    /// sheet.
    ResetSelectedIssuerOrFlowStateOnAndroid = 1,
}

impl UserDecisionToUseSavedCardsNextAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ResetSelectedIssuerOrFlowStateOnAndroid;
}

/// `BnplStrategy::UserDecisionToUseBnplAgainNextAction`: the action to take
/// when the user decides to use BNPL again (for example, returns to the Pay
/// Later tab when the flow state already exists).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum UserDecisionToUseBnplAgainNextAction {
    /// Desktop: Do nothing (user has already navigated or flow is ongoing).
    DoNothing = 0,
    /// Android: Re-show the BNPL issuer selection UI with cached checkout
    /// amount.
    ReshowSelectBnplIssuerUiOnAndroid = 1,
}

impl UserDecisionToUseBnplAgainNextAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ReshowSelectBnplIssuerUiOnAndroid;
}

/// `BnplStrategy`: a strategy for handling a BNPL autofill flow, with different
/// implementations for different operating systems. The C++ creates it lazily
/// in the PaymentsAutofillClient when it is needed.
///
/// The default methods are the `NOTREACHED()` bodies of the C++. An
/// implementation overrides every method that its platform reaches.
pub trait BnplStrategy {
    /// `GetNextActionOnSuggestionsShown()`: the next action after the user has
    /// been shown a payment method autofill suggestion.
    fn get_next_action_on_suggestions_shown(&self) -> SuggestionsShownNextAction {
        unreachable!("NOTREACHED: BnplStrategy::GetNextActionOnSuggestionsShown")
    }

    /// `GetNextActionOnUserDecisionToUseBnpl()`: the next action after the user
    /// has decided to use BNPL.
    fn get_next_action_on_user_decision_to_use_bnpl(&self) -> UserDecisionToUseBnplNextAction {
        unreachable!("NOTREACHED: BnplStrategy::GetNextActionOnUserDecisionToUseBnpl")
    }

    /// `GetNextActionOnUserDecisionToUseBnplAgain()`: the next action when the
    /// user decides to use BNPL again.
    fn get_next_action_on_user_decision_to_use_bnpl_again(
        &self,
    ) -> UserDecisionToUseBnplAgainNextAction {
        unreachable!("NOTREACHED: BnplStrategy::GetNextActionOnUserDecisionToUseBnplAgain")
    }

    /// `GetNextActionOnAmountExtractionReturned()`: the next action after the
    /// amount extraction is finished.
    fn get_next_action_on_amount_extraction_returned(
        &self,
    ) -> BnplAmountExtractionReturnedNextAction {
        unreachable!("NOTREACHED: BnplStrategy::GetNextActionOnAmountExtractionReturned")
    }

    /// `GetBeforeViewSwitchAction()`: the action to take before switching to
    /// the next view.
    fn get_before_view_switch_action(&self) -> BeforeSwitchingViewAction {
        unreachable!("NOTREACHED: BnplStrategy::GetBeforeViewSwitchAction")
    }

    /// `GetNextActionOnAiBasedAmountExtractionReturned()`: the next action after
    /// the AI-based amount extraction is finished.
    fn get_next_action_on_ai_based_amount_extraction_returned(
        &self,
    ) -> BnplAiBasedAmountExtractionReturnedNextAction {
        unreachable!("NOTREACHED: BnplStrategy::GetNextActionOnAiBasedAmountExtractionReturned")
    }

    /// `GetNextActionOnUserDecisionToUseSavedCards()`: the next action when the
    /// user decides to use saved cards.
    fn get_next_action_on_user_decision_to_use_saved_cards(
        &self,
    ) -> UserDecisionToUseSavedCardsNextAction {
        unreachable!("NOTREACHED: BnplStrategy::GetNextActionOnUserDecisionToUseSavedCards")
    }

    /// `GetUiDismissalAction()`: the action to take to dismiss the active BNPL
    /// UI.
    fn get_ui_dismissal_action(&self) -> UiDismissalAction {
        unreachable!("NOTREACHED: BnplStrategy::GetUiDismissalAction")
    }

    /// `ShouldRemoveExistingUiOnServerReturn(result)`: whether the existing UI
    /// should be removed after a server response. `result` is used by platforms
    /// to check if the UI should remain open.
    fn should_remove_existing_ui_on_server_return(&self, result: PaymentsRpcResult) -> bool;
}
