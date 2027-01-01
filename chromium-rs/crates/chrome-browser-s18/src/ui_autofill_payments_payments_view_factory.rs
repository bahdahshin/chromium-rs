// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/autofill/payments/payments_view_factory.h`.
//!
//! The header declares the factory functions that create and show the payments
//! dialogs. No `.cc` of this slice defines them: the implementations, and the
//! controllers and views, are in other files. So [`PaymentsViewFactory`] is the
//! interface, with one method per function, and the classes are associated
//! types.
//!
//! `base::WeakPtr<T>` is `Weak<T>`, and a raw pointer that the C++ does not own
//! is `&T` or `Weak<T>`. The two functions inside `#if !BUILDFLAG(IS_ANDROID)`
//! are methods here too, since this crate ports the Linux and ChromeOS side.

use std::rc::Weak;

/// The factory of the payments views. Each method is one of the
/// `CreateAndShow...` functions of the header.
pub trait PaymentsViewFactory {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `AutofillProgressDialogController`.
    type ProgressDialogController: ?Sized;
    /// `AutofillProgressDialogView`.
    type ProgressDialogView: ?Sized;
    /// `AutofillErrorDialogController`.
    type ErrorDialogController: ?Sized;
    /// `AutofillErrorDialogView`.
    type ErrorDialogView: ?Sized;
    /// `CardUnmaskAuthenticationSelectionDialogController`.
    type CardUnmaskAuthenticationSelectionDialogController: ?Sized;
    /// `CardUnmaskAuthenticationSelectionDialog`.
    type CardUnmaskAuthenticationSelectionDialog: ?Sized;
    /// `CardUnmaskOtpInputDialogController`.
    type CardUnmaskOtpInputDialogController: ?Sized;
    /// `CardUnmaskOtpInputDialogView`.
    type CardUnmaskOtpInputDialogView: ?Sized;
    /// `payments::PaymentsWindowUserConsentDialogController`.
    type PaymentsWindowUserConsentDialogController: ?Sized;
    /// `payments::PaymentsWindowUserConsentDialog`.
    type PaymentsWindowUserConsentDialog: ?Sized;
    /// `BnplTosController`.
    type BnplTosController: ?Sized;
    /// `BnplTosView`.
    type BnplTosView: ?Sized;
    /// `SaveAndFillDialogController`.
    type SaveAndFillDialogController: ?Sized;
    /// `SaveAndFillDialogView`.
    type SaveAndFillDialogView: ?Sized;
    /// `payments::SelectBnplIssuerDialogController`.
    type SelectBnplIssuerDialogController: ?Sized;
    /// `payments::SelectBnplIssuerView`.
    type SelectBnplIssuerView: ?Sized;

    /// `CreateAndShowProgressDialog`. On Desktop the widget owns the view, and
    /// deletes it on dismissal.
    fn create_and_show_progress_dialog(
        &self,
        controller: Weak<Self::ProgressDialogController>,
        web_contents: &Self::WebContents,
    ) -> Box<Self::ProgressDialogView>;

    /// `CreateAndShowAutofillErrorDialog`.
    fn create_and_show_autofill_error_dialog(
        &self,
        controller: &Self::ErrorDialogController,
        web_contents: &Self::WebContents,
    ) -> Weak<Self::ErrorDialogView>;

    /// `CreateAndShowCardUnmaskAuthenticationSelectionDialog`. The dialog is
    /// owned by its widget, so the result is a non-owning pointer.
    fn create_and_show_card_unmask_authentication_selection_dialog(
        &self,
        web_contents: &Self::WebContents,
        controller: &Self::CardUnmaskAuthenticationSelectionDialogController,
    ) -> Option<Weak<Self::CardUnmaskAuthenticationSelectionDialog>>;

    /// `CreateAndShowOtpInputDialog`: the dialog where the user types the OTP
    /// that unmasks the credit card.
    fn create_and_show_otp_input_dialog(
        &self,
        controller: Weak<Self::CardUnmaskOtpInputDialogController>,
        web_contents: &Self::WebContents,
    ) -> Weak<Self::CardUnmaskOtpInputDialogView>;

    /// `CreateAndShowPaymentsWindowUserConsentDialog`. Accepting the dialog
    /// gives the user consent, and the payments window flow starts. Cancelling
    /// it ends the flow.
    fn create_and_show_payments_window_user_consent_dialog(
        &self,
        controller: Weak<Self::PaymentsWindowUserConsentDialogController>,
        web_contents: &Self::WebContents,
        accept_callback: Box<dyn FnOnce()>,
        cancel_callback: Box<dyn FnOnce()>,
    ) -> Weak<Self::PaymentsWindowUserConsentDialog>;

    /// `CreateAndShowBnplTos`: the BNPL terms of service.
    fn create_and_show_bnpl_tos(
        &self,
        controller: Weak<Self::BnplTosController>,
        web_contents: &Self::WebContents,
    ) -> Box<Self::BnplTosView>;

    /// `CreateAndShowSaveAndFillDialog` (not on Android). A centered modal
    /// dialog, which saves a new credit card and fills it into the form.
    fn create_and_show_save_and_fill_dialog(
        &self,
        controller: Weak<Self::SaveAndFillDialogController>,
        web_contents: &Self::WebContents,
    ) -> Box<Self::SaveAndFillDialogView>;

    /// `CreateAndShowBnplIssuerSelectionDialog` (not on Android). With
    /// `has_seen_ai_terms`, the throbber is shown while the server infers the
    /// checkout amount.
    fn create_and_show_bnpl_issuer_selection_dialog(
        &self,
        controller: Weak<Self::SelectBnplIssuerDialogController>,
        web_contents: &Self::WebContents,
        has_seen_ai_terms: bool,
    ) -> Box<Self::SelectBnplIssuerView>;
}
