// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/content/secure_payment_confirmation_view.h`.
//!
//! An interface. The platform views implement it, and they are not in this
//! crate. The `model_` member of the C++ base class is a field of each
//! implementation, since the trait has no state.
//!
//! `SecurePaymentConfirmationView::Create` is defined in two places. The
//! platform views define the real factory, which is not in this slice. The
//! stub file `secure_payment_confirmation_view_stub.cc` defines the other one,
//! which returns a null pointer; it is [`create`] here.

use std::rc::Weak;

use crate::secure_payment_confirmation_model::SecurePaymentConfirmationModel;

/// `SecurePaymentConfirmationView::Create(payment_ui_observer)` as the stub
/// file defines it: it returns a null `WeakPtr`, which is `None`. The
/// observer is `payments::PaymentUIObserver`, which is in no crate, so it is
/// a type parameter that is not used.
pub fn create<V, O>(_payment_ui_observer: Weak<O>) -> Option<Weak<V>>
where
    V: SecurePaymentConfirmationView + ?Sized,
    O: ?Sized,
{
    None
}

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
