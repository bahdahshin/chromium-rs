// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/content/secure_payment_confirmation_model.h` and
//! `secure_payment_confirmation_model.cc`.
//!
//! The C++ `std::u16string` values are `Vec<u16>` here, as in the rest of the
//! port (`String16`). The header logos and the instrument icon are borrowed
//! from the payment app that owns them, so the model holds references with
//! the lifetime `'a` where C++ holds raw pointers.

use std::rc::{Rc, Weak};

use ui_gfx_codec_s1::skia::SkBitmap;

use crate::payment_app::PaymentEntityLogo;

/// `std::u16string`.
pub type String16 = Vec<u16>;

/// `payments::SecurePaymentConfirmationModel`: the values shown in the secure
/// payment confirmation sheet.
#[derive(Debug)]
pub struct SecurePaymentConfirmationModel<'a> {
    header_logos: Vec<&'a PaymentEntityLogo>,
    title: String16,
    merchant_name: Option<String16>,
    merchant_origin: Option<String16>,
    instrument_value: String16,
    instrument_details_value: String16,
    instrument_icon: Option<&'a SkBitmap>,
    total_value: String16,
    verify_button_label: String16,
    cancel_button_label: String16,
    progress_bar_visible: bool,
    verify_button_enabled: bool,
    verify_button_visible: bool,
    cancel_button_enabled: bool,
    cancel_button_visible: bool,
    footer_visible: bool,
    footer_label: String16,
    footer_link_label: String16,
    opt_out_visible: bool,
    opt_out_label: String16,
    opt_out_authenticator_label: String16,
    opt_out_link_label: String16,
    relying_party_id: String16,
}

impl Default for SecurePaymentConfirmationModel<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> SecurePaymentConfirmationModel<'a> {
    /// `SecurePaymentConfirmationModel()`: the default values of the C++
    /// members, which are empty strings and `nullopt`, and the visibility and
    /// enabled flags as below.
    pub fn new() -> Self {
        Self {
            header_logos: Vec::new(),
            title: Vec::new(),
            merchant_name: None,
            merchant_origin: None,
            instrument_value: Vec::new(),
            instrument_details_value: Vec::new(),
            instrument_icon: None,
            total_value: Vec::new(),
            verify_button_label: Vec::new(),
            cancel_button_label: Vec::new(),
            progress_bar_visible: false,
            verify_button_enabled: true,
            verify_button_visible: true,
            cancel_button_enabled: true,
            cancel_button_visible: true,
            footer_visible: false,
            footer_label: Vec::new(),
            footer_link_label: Vec::new(),
            opt_out_visible: false,
            opt_out_label: Vec::new(),
            opt_out_authenticator_label: Vec::new(),
            opt_out_link_label: Vec::new(),
            relying_party_id: Vec::new(),
        }
    }

    /// `header_logos()`: the logos, in the order they were set.
    pub fn header_logos(&self) -> Vec<&'a PaymentEntityLogo> {
        self.header_logos.clone()
    }

    /// `set_header_logos(...)`.
    pub fn set_header_logos(&mut self, header_logos: Vec<&'a PaymentEntityLogo>) {
        self.header_logos = header_logos;
    }

    /// `title()`.
    pub fn title(&self) -> &String16 {
        &self.title
    }

    /// `set_title(...)`.
    pub fn set_title(&mut self, title: String16) {
        self.title = title;
    }

    /// `merchant_name()`.
    pub fn merchant_name(&self) -> &Option<String16> {
        &self.merchant_name
    }

    /// `set_merchant_name(...)`.
    pub fn set_merchant_name(&mut self, merchant_name: Option<String16>) {
        self.merchant_name = merchant_name;
    }

    /// `merchant_origin()`.
    pub fn merchant_origin(&self) -> &Option<String16> {
        &self.merchant_origin
    }

    /// `set_merchant_origin(...)`.
    pub fn set_merchant_origin(&mut self, merchant_origin: Option<String16>) {
        self.merchant_origin = merchant_origin;
    }

    /// `instrument_value()`.
    pub fn instrument_value(&self) -> &String16 {
        &self.instrument_value
    }

    /// `set_instrument_value(...)`.
    pub fn set_instrument_value(&mut self, instrument_value: String16) {
        self.instrument_value = instrument_value;
    }

    /// `instrument_details_value()`.
    pub fn instrument_details_value(&self) -> &String16 {
        &self.instrument_details_value
    }

    /// `set_instrument_details_value(...)`.
    pub fn set_instrument_details_value(&mut self, instrument_details_value: String16) {
        self.instrument_details_value = instrument_details_value;
    }

    /// `instrument_icon()`: the icon, or `None` for a null pointer.
    pub fn instrument_icon(&self) -> Option<&'a SkBitmap> {
        self.instrument_icon
    }

    /// `set_instrument_icon(...)`.
    pub fn set_instrument_icon(&mut self, instrument_icon: Option<&'a SkBitmap>) {
        self.instrument_icon = instrument_icon;
    }

    /// `total_value()`.
    pub fn total_value(&self) -> &String16 {
        &self.total_value
    }

    /// `set_total_value(...)`.
    pub fn set_total_value(&mut self, total_value: String16) {
        self.total_value = total_value;
    }

    /// `verify_button_label()`.
    pub fn verify_button_label(&self) -> &String16 {
        &self.verify_button_label
    }

    /// `set_verify_button_label(...)`.
    pub fn set_verify_button_label(&mut self, verify_button_label: String16) {
        self.verify_button_label = verify_button_label;
    }

    /// `cancel_button_label()`.
    pub fn cancel_button_label(&self) -> &String16 {
        &self.cancel_button_label
    }

    /// `set_cancel_button_label(...)`.
    pub fn set_cancel_button_label(&mut self, cancel_button_label: String16) {
        self.cancel_button_label = cancel_button_label;
    }

    /// `progress_bar_visible()`.
    pub fn progress_bar_visible(&self) -> bool {
        self.progress_bar_visible
    }

    /// `set_progress_bar_visible(...)`.
    pub fn set_progress_bar_visible(&mut self, progress_bar_visible: bool) {
        self.progress_bar_visible = progress_bar_visible;
    }

    /// `verify_button_enabled()`.
    pub fn verify_button_enabled(&self) -> bool {
        self.verify_button_enabled
    }

    /// `set_verify_button_enabled(...)`.
    pub fn set_verify_button_enabled(&mut self, verify_button_enabled: bool) {
        self.verify_button_enabled = verify_button_enabled;
    }

    /// `verify_button_visible()`.
    pub fn verify_button_visible(&self) -> bool {
        self.verify_button_visible
    }

    /// `set_verify_button_visible(...)`.
    pub fn set_verify_button_visible(&mut self, verify_button_visible: bool) {
        self.verify_button_visible = verify_button_visible;
    }

    /// `cancel_button_enabled()`.
    pub fn cancel_button_enabled(&self) -> bool {
        self.cancel_button_enabled
    }

    /// `set_cancel_button_enabled(...)`.
    pub fn set_cancel_button_enabled(&mut self, cancel_button_enabled: bool) {
        self.cancel_button_enabled = cancel_button_enabled;
    }

    /// `cancel_button_visible()`.
    pub fn cancel_button_visible(&self) -> bool {
        self.cancel_button_visible
    }

    /// `set_cancel_button_visible(...)`.
    pub fn set_cancel_button_visible(&mut self, cancel_button_visible: bool) {
        self.cancel_button_visible = cancel_button_visible;
    }

    /// `footer_visible()`.
    pub fn footer_visible(&self) -> bool {
        self.footer_visible
    }

    /// `set_footer_visible(...)`.
    pub fn set_footer_visible(&mut self, footer_visible: bool) {
        self.footer_visible = footer_visible;
    }

    /// `footer_label()`.
    pub fn footer_label(&self) -> &String16 {
        &self.footer_label
    }

    /// `set_footer_label(...)`.
    pub fn set_footer_label(&mut self, footer_label: String16) {
        self.footer_label = footer_label;
    }

    /// `footer_link_label()`.
    pub fn footer_link_label(&self) -> &String16 {
        &self.footer_link_label
    }

    /// `set_footer_link_label(...)`.
    pub fn set_footer_link_label(&mut self, footer_link_label: String16) {
        self.footer_link_label = footer_link_label;
    }

    /// `opt_out_visible()`.
    pub fn opt_out_visible(&self) -> bool {
        self.opt_out_visible
    }

    /// `set_opt_out_visible(...)`.
    pub fn set_opt_out_visible(&mut self, opt_out_visible: bool) {
        self.opt_out_visible = opt_out_visible;
    }

    /// `opt_out_label()`.
    pub fn opt_out_label(&self) -> &String16 {
        &self.opt_out_label
    }

    /// `set_opt_out_label(...)`.
    pub fn set_opt_out_label(&mut self, opt_out_label: String16) {
        self.opt_out_label = opt_out_label;
    }

    /// `opt_out_authenticator_label()`.
    pub fn opt_out_authenticator_label(&self) -> &String16 {
        &self.opt_out_authenticator_label
    }

    /// `set_opt_out_authenticator_label(...)`.
    pub fn set_opt_out_authenticator_label(&mut self, opt_out_authenticator_label: String16) {
        self.opt_out_authenticator_label = opt_out_authenticator_label;
    }

    /// `opt_out_link_label()`.
    pub fn opt_out_link_label(&self) -> &String16 {
        &self.opt_out_link_label
    }

    /// `set_opt_out_link_label(...)`.
    pub fn set_opt_out_link_label(&mut self, opt_out_link_label: String16) {
        self.opt_out_link_label = opt_out_link_label;
    }

    /// `relying_party_id()`.
    pub fn relying_party_id(&self) -> &String16 {
        &self.relying_party_id
    }

    /// `set_relying_party_id(...)`.
    pub fn set_relying_party_id(&mut self, relying_party_id: String16) {
        self.relying_party_id = relying_party_id;
    }

    /// `GetWeakPtr()`: a weak reference to a model that its owner holds in an
    /// `Rc`.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_members() {
        let model = SecurePaymentConfirmationModel::new();
        assert!(model.header_logos().is_empty());
        assert!(model.title().is_empty());
        assert_eq!(model.merchant_name(), &None);
        assert_eq!(model.merchant_origin(), &None);
        assert!(model.instrument_icon().is_none());
        assert!(!model.progress_bar_visible());
        assert!(model.verify_button_enabled());
        assert!(model.verify_button_visible());
        assert!(model.cancel_button_enabled());
        assert!(model.cancel_button_visible());
        assert!(!model.footer_visible());
        assert!(!model.opt_out_visible());
    }

    #[test]
    fn setters_store_the_values() {
        let mut model = SecurePaymentConfirmationModel::new();
        let title: String16 = "Use Touch ID to verify and complete your purchase?"
            .encode_utf16()
            .collect();
        model.set_title(title.clone());
        model.set_merchant_name(Some("Test Merchant".encode_utf16().collect()));
        model.set_progress_bar_visible(true);
        model.set_verify_button_enabled(false);
        model.set_footer_visible(true);
        assert_eq!(model.title(), &title);
        assert!(model.merchant_name().is_some());
        assert!(model.progress_bar_visible());
        assert!(!model.verify_button_enabled());
        assert!(model.footer_visible());
    }
    /// `SecurePaymentConfirmationModelTest.SmokeTest`: every setter is read back
    /// by its getter, and the visibility and enabled flags change.
    #[test]
    fn smoke_test() {
        let mut model = SecurePaymentConfirmationModel::new();
        let header_logos: Vec<&PaymentEntityLogo> = Vec::new();
        let title: String16 = "Use Touch ID to verify and complete your purchase?"
            .encode_utf16()
            .collect();
        let merchant_name: Option<String16> = Some("Test Merchant".encode_utf16().collect());
        let merchant_origin: Option<String16> = Some("merchant.com".encode_utf16().collect());
        let instrument_value: String16 = "Mastercard".encode_utf16().collect();
        let instrument_details_value: String16 = "****4444".encode_utf16().collect();
        let instrument_icon = SkBitmap::default();
        let total_value: String16 = "$20.00 USD".encode_utf16().collect();
        let verify_button_label: String16 = "Verify".encode_utf16().collect();
        let cancel_button_label: String16 = "Cancel".encode_utf16().collect();
        let footer_label: String16 = "Footer".encode_utf16().collect();
        let footer_link_label: String16 = "Footer Link".encode_utf16().collect();
        let opt_out_label: String16 = "Opt Out".encode_utf16().collect();
        let opt_out_authenticator_label: String16 =
            "Opt Out Authenticator".encode_utf16().collect();
        let opt_out_link_label: String16 = "Opt Out Link".encode_utf16().collect();
        let relying_party_id: String16 = "example.test".encode_utf16().collect();

        model.set_header_logos(header_logos.clone());
        assert_eq!(header_logos.len(), model.header_logos().len());
        model.set_title(title.clone());
        assert_eq!(&title, model.title());
        model.set_merchant_name(merchant_name.clone());
        assert_eq!(&merchant_name, model.merchant_name());
        model.set_merchant_origin(merchant_origin.clone());
        assert_eq!(&merchant_origin, model.merchant_origin());
        model.set_instrument_value(instrument_value.clone());
        assert_eq!(&instrument_value, model.instrument_value());
        model.set_instrument_details_value(instrument_details_value.clone());
        assert_eq!(&instrument_details_value, model.instrument_details_value());
        model.set_instrument_icon(Some(&instrument_icon));
        assert!(std::ptr::eq(instrument_icon_ref(&model), &instrument_icon));
        model.set_total_value(total_value.clone());
        assert_eq!(&total_value, model.total_value());
        model.set_verify_button_label(verify_button_label.clone());
        assert_eq!(&verify_button_label, model.verify_button_label());
        model.set_cancel_button_label(cancel_button_label.clone());
        assert_eq!(&cancel_button_label, model.cancel_button_label());
        model.set_footer_label(footer_label.clone());
        assert_eq!(&footer_label, model.footer_label());
        model.set_footer_link_label(footer_link_label.clone());
        assert_eq!(&footer_link_label, model.footer_link_label());
        model.set_opt_out_label(opt_out_label.clone());
        assert_eq!(&opt_out_label, model.opt_out_label());
        model.set_opt_out_authenticator_label(opt_out_authenticator_label.clone());
        assert_eq!(
            &opt_out_authenticator_label,
            model.opt_out_authenticator_label()
        );
        model.set_opt_out_link_label(opt_out_link_label.clone());
        assert_eq!(&opt_out_link_label, model.opt_out_link_label());
        model.set_relying_party_id(relying_party_id.clone());
        assert_eq!(&relying_party_id, model.relying_party_id());

        // Default values for visibility and enabled states.
        assert!(!model.progress_bar_visible());
        assert!(model.verify_button_enabled());
        assert!(model.verify_button_visible());
        assert!(model.cancel_button_enabled());
        assert!(model.cancel_button_visible());
        assert!(!model.footer_visible());
        assert!(!model.opt_out_visible());

        model.set_progress_bar_visible(true);
        model.set_verify_button_enabled(false);
        model.set_verify_button_visible(false);
        model.set_cancel_button_enabled(false);
        model.set_cancel_button_visible(false);
        model.set_footer_visible(true);
        model.set_opt_out_visible(true);
        assert!(model.progress_bar_visible());
        assert!(!model.verify_button_enabled());
        assert!(!model.verify_button_visible());
        assert!(!model.cancel_button_enabled());
        assert!(!model.cancel_button_visible());
        assert!(model.footer_visible());
        assert!(model.opt_out_visible());
    }

    fn instrument_icon_ref<'a>(model: &SecurePaymentConfirmationModel<'a>) -> &'a SkBitmap {
        model.instrument_icon().expect("the icon was set")
    }
}
