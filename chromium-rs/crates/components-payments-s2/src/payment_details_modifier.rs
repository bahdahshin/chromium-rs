// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/payment_details_modifier.{h,cc}`.

use chromium_base::value::{Dict, Value};

use crate::payment_item::PaymentItem;
use crate::payment_method_data::PaymentMethodData;

/// The spec's names of the properties.
const TOTAL: &str = "total";
const SUPPORTED_METHODS: &str = "supportedMethods";
const DATA: &str = "data";

/// Modifiers for a payment method identifier. The remaining fields apply only
/// if the user selects that payment method.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaymentDetailsModifier {
    /// A payment method identifier and any associated payment method specific
    /// data.
    pub method_data: PaymentMethodData,
    /// Overrides the total of the PaymentDetails for the payment method
    /// identifiers in `method_data`.
    pub total: Option<PaymentItem>,
    /// Display items appended to the display items of the PaymentDetails for
    /// the payment method identifiers in `method_data`.
    pub additional_display_items: Vec<PaymentItem>,
}

impl PaymentDetailsModifier {
    /// Creates a dictionary with the properties of this PaymentDetailsModifier.
    /// `total` is left out when it is not set.
    pub fn to_value_dict(&self) -> Dict {
        let mut result = Dict::new();
        result.insert(
            SUPPORTED_METHODS.to_owned(),
            Value::from(self.method_data.supported_method.as_str()),
        );
        result.insert(DATA.to_owned(), Value::from(self.method_data.data.as_str()));
        if let Some(total) = &self.total {
            result.insert(TOTAL.to_owned(), Value::Dict(total.to_value_dict()));
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::components::payments::mojom::payment_request_data::PaymentCurrencyAmount;

    #[test]
    fn empty_payment_details_modifier_dictionary() {
        let mut expected_value = Dict::new();
        expected_value.insert("supportedMethods".to_owned(), Value::from(""));
        expected_value.insert("data".to_owned(), Value::from(""));

        let payment_details_modifier = PaymentDetailsModifier::default();
        assert_eq!(expected_value, payment_details_modifier.to_value_dict());
    }

    #[test]
    fn populated_details_modifier_dictionary() {
        let mut item_dict = Dict::new();
        item_dict.insert("label".to_owned(), Value::from("Gratuity"));
        let mut amount_dict = Dict::new();
        amount_dict.insert("currency".to_owned(), Value::from("USD"));
        amount_dict.insert("value".to_owned(), Value::from("139.99"));
        item_dict.insert("amount".to_owned(), Value::Dict(amount_dict));
        item_dict.insert("pending".to_owned(), Value::Bool(false));

        let mut expected_value = Dict::new();
        expected_value.insert("supportedMethods".to_owned(), Value::from("basic-card"));
        expected_value.insert(
            "data".to_owned(),
            Value::from("{\"supportedNetworks\":[\"visa\",\"mastercard\"]}"),
        );
        expected_value.insert("total".to_owned(), Value::Dict(item_dict));

        let mut payment_details_modifier = PaymentDetailsModifier::default();
        payment_details_modifier.method_data.supported_method = "basic-card".to_owned();
        payment_details_modifier.method_data.data =
            "{\"supportedNetworks\":[\"visa\",\"mastercard\"]}".to_owned();
        payment_details_modifier.total = Some(PaymentItem {
            label: "Gratuity".to_owned(),
            amount: Some(PaymentCurrencyAmount {
                currency: "USD".to_owned(),
                value: "139.99".to_owned(),
            }),
            pending: false,
        });
        assert_eq!(expected_value, payment_details_modifier.to_value_dict());
    }

    #[test]
    fn payment_details_modifier_equality() {
        let mut details_modifier1 = PaymentDetailsModifier::default();
        let mut details_modifier2 = PaymentDetailsModifier::default();
        assert_eq!(details_modifier1, details_modifier2);

        details_modifier1.method_data.supported_method = "BobPay".to_owned();
        assert_ne!(details_modifier1, details_modifier2);
        details_modifier2.method_data.supported_method = "China UnionPay".to_owned();
        assert_ne!(details_modifier1, details_modifier2);
        details_modifier2.method_data.supported_method = "BobPay".to_owned();
        assert_eq!(details_modifier1, details_modifier2);

        details_modifier1.method_data.data =
            "{\"supportedNetworks\":[\"visa\",\"mastercard\"]}".to_owned();
        assert_ne!(details_modifier1, details_modifier2);
        details_modifier2.method_data.data =
            "{\"supportedNetworks\":[\"visa\",\"mastercard\"]}".to_owned();
        assert_eq!(details_modifier1, details_modifier2);

        details_modifier1.total = Some(PaymentItem {
            label: "Total".to_owned(),
            ..PaymentItem::default()
        });
        assert_ne!(details_modifier1, details_modifier2);
        details_modifier2.total = Some(PaymentItem {
            label: "Gratuity".to_owned(),
            ..PaymentItem::default()
        });
        assert_ne!(details_modifier1, details_modifier2);
        details_modifier2
            .total
            .get_or_insert_with(PaymentItem::default)
            .label = "Total".to_owned();
        assert_eq!(details_modifier1, details_modifier2);

        let payment_item = PaymentItem {
            label: "Tax".to_owned(),
            ..PaymentItem::default()
        };
        let display_items1 = vec![payment_item.clone()];
        details_modifier1.additional_display_items = display_items1.clone();
        assert_ne!(details_modifier1, details_modifier2);
        details_modifier2.additional_display_items = vec![payment_item.clone(), payment_item];
        assert_ne!(details_modifier1, details_modifier2);
        details_modifier2.additional_display_items = display_items1;
        assert_eq!(details_modifier1, details_modifier2);
    }
}
