// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/content/secure_payment_confirmation_view.h`.
//!
//! An interface. The platform views implement it, and they are not in this
//! crate. The `Create` factory is defined by those platform views too.

use std::rc::Weak;

use crate::secure_payment_confirmation_model::SecurePaymentConfirmationModel;

/// `payments::SecurePaymentConfirmationView`.
pub trait SecurePaymentConfirmationView {
    /// `content::WebContents`.
    type WebContents: ?Sized;

    /// `ShowDialog(content::WebContents*, base::WeakPtr<Model>, VerifyCallback,
    /// AnotherWayCallback, CancelCallback, OptOutCallback)`.
    fn show_dialog(
        &mut self,
        web_contents: &mut Self::WebContents,
        model: Weak<SecurePaymentConfirmationModel<'_>>,
        verify_callback: Box<dyn FnOnce()>,
        another_way_callback: Box<dyn FnOnce()>,
        cancel_callback: Box<dyn FnOnce()>,
        opt_out_callback: Box<dyn FnOnce()>,
    );

    /// `OnModelUpdated()`.
    fn on_model_updated(&mut self);

    /// `HideDialog()`.
    fn hide_dialog(&mut self);

    /// `ClickOptOutForTesting()`.
    fn click_opt_out_for_testing(&mut self) -> bool;
}
