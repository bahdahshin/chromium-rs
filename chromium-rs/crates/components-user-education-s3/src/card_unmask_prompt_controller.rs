// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ui/payments/card_unmask_prompt_controller.h`,
//! an interface.
//!
//! The C++ declares some methods only for iOS and Android. Those are not in this
//! trait. The types of the C++ that this interface uses are associated types:
//! the credit card ([`CardUnmaskPromptController::CreditCard`]), the view
//! ([`CardUnmaskPromptController::View`]), the payments result
//! ([`CardUnmaskPromptController::PaymentsRpcResult`]).

use chromium_base::time::TimeDelta;

/// `autofill::CardUnmaskPromptController`: the controller of the dialog that asks
/// for the CVC or the expiration date of a card.
pub trait CardUnmaskPromptController {
    /// `CreditCard`.
    type CreditCard;
    /// `CardUnmaskPromptView`.
    type View;
    /// `payments::PaymentsAutofillClient::PaymentsRpcResult`.
    type PaymentsRpcResult;

    /// `ShowPrompt(view_factory)`: the view is created by `view_factory`.
    fn show_prompt(&mut self, view_factory: Box<dyn FnOnce() -> Self::View>);

    /// `OnUnmaskDialogClosed()`.
    fn on_unmask_dialog_closed(&mut self);

    /// `OnUnmaskPromptAccepted(cvc, exp_month, exp_year, enable_fido_auth,
    /// was_checkbox_visible)`.
    fn on_unmask_prompt_accepted(
        &mut self,
        cvc: &str,
        exp_month: &str,
        exp_year: &str,
        enable_fido_auth: bool,
        was_checkbox_visible: bool,
    );

    /// `NewCardLinkClicked()`.
    fn new_card_link_clicked(&mut self);

    /// `GetWindowTitle()`.
    fn get_window_title(&self) -> String;

    /// `GetInstructionsMessage()`.
    fn get_instructions_message(&self) -> String;

    /// `GetOkButtonLabel()`.
    fn get_ok_button_label(&self) -> String;

    /// `GetCvcImageRid()`: the resource id of the CVC image.
    fn get_cvc_image_rid(&self) -> i32;

    /// `ShouldRequestExpirationDate()`.
    fn should_request_expiration_date(&self) -> bool;

    /// `GetVerificationResult()`.
    fn get_verification_result(&self) -> Self::PaymentsRpcResult;

    /// `IsVirtualCard()`.
    fn is_virtual_card(&self) -> bool;

    /// `GetCreditCard()`.
    fn get_credit_card(&self) -> &Self::CreditCard;

    /// `GetCvcTooltipResourceId()`: not on iOS. It may change the controller.
    fn get_cvc_tooltip_resource_id(&mut self) -> i32;

    /// `InputCvcIsValid(input_text)`.
    fn input_cvc_is_valid(&self, input_text: &str) -> bool;

    /// `InputExpirationIsValid(month, year)`.
    fn input_expiration_is_valid(&self, month: &str, year: &str) -> bool;

    /// `GetExpectedCvcLength()`.
    fn get_expected_cvc_length(&self) -> i32;

    /// `IsChallengeOptionPresent()`.
    fn is_challenge_option_present(&self) -> bool;

    /// `GetSuccessMessageDuration()`.
    fn get_success_message_duration(&self) -> TimeDelta;
}
