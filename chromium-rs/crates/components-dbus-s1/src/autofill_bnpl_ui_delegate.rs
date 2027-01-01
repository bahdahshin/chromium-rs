// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ui/payments/bnpl_ui_delegate.h`.
//!
//! An interface: the dialogs are implemented elsewhere. The types that the C++
//! interface names in other crates or in generated code (`BnplIssuerContext`,
//! `BnplIssuer`, `BnplTosModel`, `AutofillProgressUiType`,
//! `AutofillErrorDialogContext` and `base::i18n::LanguageTag`) are associated
//! types of the trait, so the caller names them.

/// The dialogs of buy-now-pay-later. `payments::BnplUiDelegate` in C++.
pub trait BnplUiDelegate {
    /// `payments::BnplIssuerContext`.
    type IssuerContext;
    /// `BnplIssuer`.
    type Issuer;
    /// `base::i18n::LanguageTag`.
    type LanguageTag;
    /// `payments::BnplTosModel`.
    type TosModel;
    /// `AutofillProgressUiType`.
    type ProgressUiType;
    /// `AutofillErrorDialogContext`.
    type ErrorDialogContext;

    /// Shows the dialog that selects a buy-now-pay-later issuer. The selected
    /// callback runs for each selection, and the cancel callback once.
    fn show_select_bnpl_issuer_ui(
        &mut self,
        bnpl_issuer_context: Vec<Self::IssuerContext>,
        app_locale: &Self::LanguageTag,
        selected_issuer_callback: Box<dyn Fn(Self::Issuer)>,
        cancel_callback: Box<dyn FnOnce()>,
        has_seen_ai_terms: bool,
    );

    /// Updates the issuer dialog. `extracted_amount` is `None` if the amount is
    /// unknown.
    fn update_bnpl_issuer_ui(
        &mut self,
        issuer_contexts: Vec<Self::IssuerContext>,
        extracted_amount: Option<i64>,
        is_amount_supported_by_any_issuer: bool,
        app_locale: Option<&Self::LanguageTag>,
        selected_issuer_callback: Box<dyn FnOnce(Self::Issuer)>,
        cancel_callback: Box<dyn FnOnce()>,
    );

    /// Removes the issuer dialog, or the progress dialog, if it is shown.
    fn remove_select_bnpl_issuer_or_progress_ui(&mut self);

    /// Shows the terms of service of the buy-now-pay-later issuer.
    fn show_bnpl_tos_ui(
        &mut self,
        bnpl_tos_model: Self::TosModel,
        accept_callback: Box<dyn FnOnce()>,
        cancel_callback: Box<dyn FnOnce()>,
    );

    /// Removes the terms of service dialog, or the progress dialog, if it is
    /// shown.
    fn remove_bnpl_tos_or_progress_ui(&mut self);

    /// Shows the progress dialog of the given type.
    fn show_progress_ui(
        &mut self,
        autofill_progress_dialog_type: Self::ProgressUiType,
        cancel_callback: Box<dyn FnOnce()>,
    );

    /// Closes the progress dialog. `credit_card_fetched_successfully` tells
    /// whether the card was fetched.
    fn close_progress_ui(&mut self, credit_card_fetched_successfully: bool);

    /// Shows the error dialog for `context`.
    fn show_autofill_error_ui(&mut self, context: Self::ErrorDialogContext);
}
