// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/facilitated_payments/core/utils/facilitated_payments_ui_utils.h`.

#![allow(non_camel_case_types)]

/// `payments::facilitated::UiState`: the screen that the facilitated payments
/// UI shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiState {
    /// No UI is shown.
    kHidden = 0,
    /// The FOP selector is shown.
    kFopSelector = 1,
    /// The progress screen is shown.
    kProgressScreen = 2,
    /// The error screen is shown.
    kErrorScreen = 3,
}

impl UiState {
    /// `kMaxValue`.
    pub const K_MAX_VALUE: Self = Self::kErrorScreen;
}

/// `payments::facilitated::UiEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiEvent {
    /// A new screen is shown, either by opening the bottom sheet or by replacing
    /// the screen in it.
    kNewScreenShown = 0,
    /// A new screen was requested, but the bottom sheet failed to open.
    kScreenCouldNotBeShown = 1,
    /// The bottom sheet was closed, and the user did not close it.
    kScreenClosedNotByUser = 2,
    /// The user closed the bottom sheet.
    kScreenClosedByUser = 3,
}

impl UiEvent {
    /// `kMaxValue`.
    pub const K_MAX_VALUE: Self = Self::kScreenClosedByUser;
}

/// `payments::facilitated::FopSelectorAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FopSelectorAction {
    /// The user selected a FOP for payment.
    kFopSelected = 0,
    /// The user clicked the link that turns off payment for the type of FOP in
    /// the selector. It opens the settings page for that type.
    kTurnOffPaymentPromptLinkClicked = 1,
    /// The user selected "Manage payment accounts", which opens the Payments
    /// settings page.
    kManagePaymentMethodsOptionSelected = 2,
}

impl FopSelectorAction {
    /// `kMaxValue`.
    pub const K_MAX_VALUE: Self = Self::kManagePaymentMethodsOptionSelected;
}

/// `payments::facilitated::PaymentLinkFopSelectorAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaymentLinkFopSelectorAction {
    /// The user selected an eWallet for payment.
    kEwalletSelected = 0,
    /// The user selected a payment app for payment.
    kPaymentAppSelected = 1,
    /// The user clicked the link that turns off payment for the type of FOP in
    /// the selector. It opens the settings page for that type.
    kTurnOffPaymentPromptLinkClicked = 2,
    /// The user selected "Manage payment accounts", which opens the Payments
    /// settings page.
    kManagePaymentMethodsOptionSelected = 3,
}

impl PaymentLinkFopSelectorAction {
    /// `kMaxValue`.
    pub const K_MAX_VALUE: Self = Self::kManagePaymentMethodsOptionSelected;
}

/// `payments::facilitated::ProgressScreenType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressScreenType {
    kPayment = 0,
    kAccountLinking = 1,
}

impl ProgressScreenType {
    /// `kMaxValue`.
    pub const K_MAX_VALUE: Self = Self::kAccountLinking;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_max_values_match_the_header() {
        assert_eq!(UiState::kHidden as i32, 0);
        assert_eq!(UiState::K_MAX_VALUE as i32, 3);
        assert_eq!(UiEvent::kScreenCouldNotBeShown as i32, 1);
        assert_eq!(UiEvent::K_MAX_VALUE as i32, 3);
        assert_eq!(
            FopSelectorAction::kTurnOffPaymentPromptLinkClicked as i32,
            1
        );
        assert_eq!(FopSelectorAction::K_MAX_VALUE as i32, 2);
        assert_eq!(PaymentLinkFopSelectorAction::kPaymentAppSelected as i32, 1);
        assert_eq!(PaymentLinkFopSelectorAction::K_MAX_VALUE as i32, 3);
        assert_eq!(ProgressScreenType::kAccountLinking as i32, 1);
        assert_eq!(ProgressScreenType::K_MAX_VALUE as i32, 1);
    }
}
