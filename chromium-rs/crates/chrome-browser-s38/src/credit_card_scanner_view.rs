// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/autofill/payments/credit_card_scanner_view.{h,cc}`.
//!
//! The Linux side of the class: `CanShow()` is false and `Create()` returns no
//! view, as the C++ does outside Android. The delegate and the web contents
//! are not used here, so they are generic.

use std::rc::Weak;

/// `autofill::CreditCardScannerView`: the view for the credit card scanner UI.
/// Owned by the controller.
pub trait CreditCardScannerView {
    /// Shows the UI for scanning credit cards.
    fn show(&mut self);
}

/// `CreditCardScannerView::CanShow()`: returns true if the platform implements
/// the credit card scanner UI and the device supports scanning credit cards.
pub fn can_show() -> bool {
    false
}

/// `CreditCardScannerView::Create()`: creates a view for the credit card scanner
/// UI. Should be called only if `can_show()` returns true. Returns `None`, as
/// the C++ does on this platform.
pub fn create<D: ?Sized, W: ?Sized>(
    _delegate: Weak<D>,
    _web_contents: Option<&W>,
) -> Option<Box<dyn CreditCardScannerView>> {
    None
}
