// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/desktop_bnpl_strategy.h`
//! and `.cc`.

use chromium_base::feature::FeatureList;
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s15::bnpl_strategy::{
    BeforeSwitchingViewAction, BnplAiBasedAmountExtractionReturnedNextAction,
    BnplAmountExtractionReturnedNextAction, BnplStrategy, SuggestionsShownNextAction,
    UiDismissalAction, UserDecisionToUseBnplAgainNextAction, UserDecisionToUseBnplNextAction,
    UserDecisionToUseSavedCardsNextAction,
};
use components_autofill_s3::autofill_payments_features::AUTOFILL_ENABLE_PAY_NOW_PAY_LATER_TABS;

/// `DesktopBnplStrategy`: the desktop implementation of the [`BnplStrategy`]
/// interface. It defines the logic of a BNPL flow on the Desktop platform.
///
/// The C++ reads `base::FeatureList::IsEnabled` globally. Here the feature
/// state is given to the constructor, so each strategy has its own features.
#[derive(Clone, Debug, Default)]
pub struct DesktopBnplStrategy {
    features: FeatureList,
}

impl DesktopBnplStrategy {
    /// `DesktopBnplStrategy()`, with the feature state `features`.
    pub fn new(features: FeatureList) -> Self {
        Self { features }
    }
}

impl BnplStrategy for DesktopBnplStrategy {
    fn get_next_action_on_suggestions_shown(&self) -> SuggestionsShownNextAction {
        SuggestionsShownNextAction::NotifyUpdateCallbackOfSuggestionsShownResponse
    }

    fn get_next_action_on_user_decision_to_use_bnpl(&self) -> UserDecisionToUseBnplNextAction {
        if self
            .features
            .is_enabled(&AUTOFILL_ENABLE_PAY_NOW_PAY_LATER_TABS)
        {
            return UserDecisionToUseBnplNextAction::DoNothing;
        }
        UserDecisionToUseBnplNextAction::ShowSelectBnplIssuerUiForDesktop
    }

    fn get_next_action_on_user_decision_to_use_bnpl_again(
        &self,
    ) -> UserDecisionToUseBnplAgainNextAction {
        UserDecisionToUseBnplAgainNextAction::DoNothing
    }

    fn get_next_action_on_amount_extraction_returned(
        &self,
    ) -> BnplAmountExtractionReturnedNextAction {
        BnplAmountExtractionReturnedNextAction::NotifyUpdateCallbackOfAmountExtractionReturnedResponse
    }

    fn get_before_view_switch_action(&self) -> BeforeSwitchingViewAction {
        BeforeSwitchingViewAction::CloseCurrentUi
    }

    fn get_next_action_on_ai_based_amount_extraction_returned(
        &self,
    ) -> BnplAiBasedAmountExtractionReturnedNextAction {
        BnplAiBasedAmountExtractionReturnedNextAction::ReplaceLoadingThrobberWithIssuerSuggestionsOnDesktop
    }

    fn get_next_action_on_user_decision_to_use_saved_cards(
        &self,
    ) -> UserDecisionToUseSavedCardsNextAction {
        UserDecisionToUseSavedCardsNextAction::UpdateDesktopPopupSuggestions
    }

    fn get_ui_dismissal_action(&self) -> UiDismissalAction {
        if self
            .features
            .is_enabled(&AUTOFILL_ENABLE_PAY_NOW_PAY_LATER_TABS)
        {
            return UiDismissalAction::HideSuggestions;
        }
        UiDismissalAction::RemoveBnplUi
    }

    fn should_remove_existing_ui_on_server_return(&self, _result: PaymentsRpcResult) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;

    /// A strategy with the `AutofillEnablePayNowPayLaterTabs` feature on or off.
    fn strategy(pay_later_tabs: bool) -> DesktopBnplStrategy {
        let mut features = FeatureList::default();
        features.set_enabled(&AUTOFILL_ENABLE_PAY_NOW_PAY_LATER_TABS, pay_later_tabs);
        DesktopBnplStrategy::new(features)
    }

    #[test]
    fn get_next_action_on_suggestions_shown() {
        assert_eq!(
            strategy(false).get_next_action_on_suggestions_shown(),
            SuggestionsShownNextAction::NotifyUpdateCallbackOfSuggestionsShownResponse
        );
    }

    #[test]
    fn get_next_action_on_user_decision_to_use_bnpl() {
        assert_eq!(
            strategy(false).get_next_action_on_user_decision_to_use_bnpl(),
            UserDecisionToUseBnplNextAction::ShowSelectBnplIssuerUiForDesktop
        );
    }

    #[test]
    fn get_next_action_on_user_decision_to_use_bnpl_pay_later_tabs() {
        assert_eq!(
            strategy(true).get_next_action_on_user_decision_to_use_bnpl(),
            UserDecisionToUseBnplNextAction::DoNothing
        );
    }

    #[test]
    fn get_next_action_on_amount_extraction_returned() {
        assert_eq!(
            strategy(false).get_next_action_on_amount_extraction_returned(),
            BnplAmountExtractionReturnedNextAction::NotifyUpdateCallbackOfAmountExtractionReturnedResponse
        );
    }

    #[test]
    fn get_before_view_switch_action() {
        assert_eq!(
            strategy(false).get_before_view_switch_action(),
            BeforeSwitchingViewAction::CloseCurrentUi
        );
    }

    #[test]
    fn get_next_action_on_ai_based_amount_extraction_returned() {
        assert_eq!(
            strategy(false).get_next_action_on_ai_based_amount_extraction_returned(),
            BnplAiBasedAmountExtractionReturnedNextAction::ReplaceLoadingThrobberWithIssuerSuggestionsOnDesktop
        );
    }

    #[test]
    fn get_next_action_on_user_decision_to_use_saved_cards() {
        assert_eq!(
            strategy(false).get_next_action_on_user_decision_to_use_saved_cards(),
            UserDecisionToUseSavedCardsNextAction::UpdateDesktopPopupSuggestions
        );
    }

    #[test]
    fn get_next_action_on_user_decision_to_use_bnpl_again() {
        assert_eq!(
            strategy(false).get_next_action_on_user_decision_to_use_bnpl_again(),
            UserDecisionToUseBnplAgainNextAction::DoNothing
        );
    }

    #[test]
    fn get_ui_dismissal_action() {
        assert_eq!(
            strategy(false).get_ui_dismissal_action(),
            UiDismissalAction::RemoveBnplUi
        );
    }

    #[test]
    fn get_ui_dismissal_action_pay_later_tabs() {
        assert_eq!(
            strategy(true).get_ui_dismissal_action(),
            UiDismissalAction::HideSuggestions
        );
    }

    #[test]
    fn should_remove_existing_ui_on_server_return() {
        let strategy = strategy(false);
        assert!(strategy.should_remove_existing_ui_on_server_return(PaymentsRpcResult::Success));
        assert!(strategy
            .should_remove_existing_ui_on_server_return(PaymentsRpcResult::PermanentFailure));
    }
}
