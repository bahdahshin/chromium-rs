// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/core/payer_data.h` and `payer_data.cc`.

use chromium_mojom::components::payments::mojom::payment_request_data::PaymentAddress;

/// `payments::PayerData`: the payer's contact details and the shipping
/// choice. `shipping_address` is a nullable mojom pointer in C++, so it is
/// an `Option` here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PayerData {
    pub payer_name: String,
    pub payer_email: String,
    pub payer_phone: String,
    pub shipping_address: Option<PaymentAddress>,
    pub selected_shipping_option_id: String,
}

impl PayerData {
    /// `PayerData(const std::string& payer_name, ...)`: takes every field in
    /// order, with the shipping address moved in.
    pub fn new(
        payer_name: &str,
        payer_email: &str,
        payer_phone: &str,
        shipping_address: Option<PaymentAddress>,
        selected_shipping_option_id: &str,
    ) -> Self {
        Self {
            payer_name: payer_name.to_string(),
            payer_email: payer_email.to_string(),
            payer_phone: payer_phone.to_string(),
            shipping_address,
            selected_shipping_option_id: selected_shipping_option_id.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_empty_fields() {
        let data = PayerData::default();
        assert_eq!(data.payer_name, "");
        assert_eq!(data.payer_email, "");
        assert_eq!(data.payer_phone, "");
        assert_eq!(data.shipping_address, None);
        assert_eq!(data.selected_shipping_option_id, "");
    }

    #[test]
    fn new_copies_every_field() {
        let address = PaymentAddress {
            country: "US".to_string(),
            ..Default::default()
        };
        let data = PayerData::new(
            "Jane",
            "jane@example.com",
            "555",
            Some(address.clone()),
            "opt1",
        );
        assert_eq!(data.payer_name, "Jane");
        assert_eq!(data.payer_email, "jane@example.com");
        assert_eq!(data.payer_phone, "555");
        assert_eq!(data.shipping_address, Some(address));
        assert_eq!(data.selected_shipping_option_id, "opt1");
    }
}
