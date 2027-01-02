// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/payment_item.{h,cc}`.
//!
//! C++ bindings for the PaymentRequest API PaymentItem. Conforms to the spec at
//! <https://w3c.github.io/payment-request/#dom-paymentitem>.

use chromium_base::value::{Dict, Value};
use chromium_mojom::components::payments::mojom::payment_request_data::PaymentCurrencyAmount;

use crate::payment_currency_amount::{
    payment_currency_amount_from_value_dict, payment_currency_amount_to_value_dict,
};

/// The spec's names of the properties.
const AMOUNT: &str = "amount";
const LABEL: &str = "label";
const PENDING: &str = "pending";

/// Information indicating what the payment request is for and the value asked
/// for.
#[derive(Clone, Debug, PartialEq)]
pub struct PaymentItem {
    /// A human-readable description of the item.
    pub label: String,
    /// The monetary amount for the item. `None` only when it was reset, as the
    /// C++ `mojom::PaymentCurrencyAmountPtr` can be null.
    pub amount: Option<PaymentCurrencyAmount>,
    /// When true, the amount is not final. This is commonly used for shipping
    /// or tax amounts that depend on the selected address or option.
    pub pending: bool,
}

impl Default for PaymentItem {
    /// `PaymentItem::PaymentItem()`: the amount is an empty amount, not null.
    fn default() -> Self {
        Self {
            label: String::new(),
            amount: Some(PaymentCurrencyAmount::default()),
            pending: false,
        }
    }
}

impl PaymentItem {
    /// Populates the properties of this PaymentItem from `dict`. Returns true if
    /// the required values are present. `pending` is optional.
    pub fn from_value_dict(&mut self, dict: &Dict) -> bool {
        let Some(label_val) = dict.get(LABEL).and_then(Value::as_str) else {
            return false;
        };
        self.label = label_val.to_owned();

        let Some(amount_dict) = dict.get(AMOUNT).and_then(Value::as_dict) else {
            return false;
        };
        let mut amount = PaymentCurrencyAmount::default();
        let parsed = payment_currency_amount_from_value_dict(amount_dict, &mut amount);
        self.amount = Some(amount);
        if !parsed {
            return false;
        }

        // Pending is optional.
        if let Some(pending) = dict.get(PENDING).and_then(Value::as_bool) {
            self.pending = pending;
        }
        true
    }

    /// Creates a dictionary with the properties of this PaymentItem. When the
    /// amount is null, the `amount` key is left out.
    pub fn to_value_dict(&self) -> Dict {
        let mut result = Dict::new();
        result.insert(LABEL.to_owned(), Value::from(self.label.as_str()));
        if let Some(amount) = &self.amount {
            result.insert(
                AMOUNT.to_owned(),
                Value::Dict(payment_currency_amount_to_value_dict(amount)),
            );
        }
        result.insert(PENDING.to_owned(), Value::Bool(self.pending));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amount_dict(currency: &str, value: &str) -> Dict {
        let mut dict = Dict::new();
        dict.insert("currency".to_owned(), Value::from(currency));
        dict.insert("value".to_owned(), Value::from(value));
        dict
    }

    #[test]
    fn payment_item_from_value_dict_success() {
        let expected = PaymentItem {
            label: "Payment Total".to_owned(),
            amount: Some(PaymentCurrencyAmount {
                currency: "NZD".to_owned(),
                value: "2,242,093.00".to_owned(),
            }),
            pending: false,
        };

        let mut item_dict = Dict::new();
        item_dict.insert("label".to_owned(), Value::from("Payment Total"));
        item_dict.insert(
            "amount".to_owned(),
            Value::Dict(amount_dict("NZD", "2,242,093.00")),
        );

        let mut actual = PaymentItem::default();
        assert!(actual.from_value_dict(&item_dict));
        assert_eq!(expected, actual);
    }

    #[test]
    fn payment_item_from_value_dict_failure() {
        let mut actual = PaymentItem::default();

        // Both a label and an amount are required.
        let mut item_dict = Dict::new();
        assert!(!actual.from_value_dict(&item_dict));
        item_dict.insert("label".to_owned(), Value::from("Payment Total"));
        assert!(!actual.from_value_dict(&item_dict));

        // Even with both present, the label must be a string.
        item_dict.insert(
            "amount".to_owned(),
            Value::Dict(amount_dict("NZD", "2,242,093.00")),
        );
        item_dict.insert("label".to_owned(), Value::Int(42));
        assert!(!actual.from_value_dict(&item_dict));

        // Test with invalid amount.
        item_dict.insert("label".to_owned(), Value::from("Some label"));
        if let Some(Value::Dict(amount)) = item_dict.get_mut("amount") {
            amount.remove("currency");
        }
        assert!(!actual.from_value_dict(&item_dict));
    }

    #[test]
    fn payment_item_equality() {
        let mut item1 = PaymentItem::default();
        let mut item2 = PaymentItem::default();
        assert_eq!(item1, item2);

        item1.label = "Subtotal".to_owned();
        assert_ne!(item1, item2);
        item2.label = "Total".to_owned();
        assert_ne!(item1, item2);
        item2.label = "Subtotal".to_owned();
        assert_eq!(item1, item2);

        item1.amount.get_or_insert_with(Default::default).value = "104.34".to_owned();
        assert_ne!(item1, item2);
        item2.amount.get_or_insert_with(Default::default).value = "104".to_owned();
        assert_ne!(item1, item2);
        item2.amount.get_or_insert_with(Default::default).value = "104.34".to_owned();
        assert_eq!(item1, item2);

        item1.pending = true;
        assert_ne!(item1, item2);
        item2.pending = true;
        assert_eq!(item1, item2);
    }

    #[test]
    fn empty_payment_item_dictionary() {
        let mut expected_value = Dict::new();
        expected_value.insert("label".to_owned(), Value::from(""));
        expected_value.insert("amount".to_owned(), Value::Dict(amount_dict("", "")));
        expected_value.insert("pending".to_owned(), Value::Bool(false));

        let payment_item = PaymentItem::default();
        assert_eq!(expected_value, payment_item.to_value_dict());
    }

    #[test]
    fn populated_payment_item_dictionary() {
        let mut expected_value = Dict::new();
        expected_value.insert("label".to_owned(), Value::from("Payment Total"));
        expected_value.insert(
            "amount".to_owned(),
            Value::Dict(amount_dict("NZD", "2,242,093.00")),
        );
        expected_value.insert("pending".to_owned(), Value::Bool(true));

        let payment_item = PaymentItem {
            label: "Payment Total".to_owned(),
            amount: Some(PaymentCurrencyAmount {
                currency: "NZD".to_owned(),
                value: "2,242,093.00".to_owned(),
            }),
            pending: true,
        };
        assert_eq!(expected_value, payment_item.to_value_dict());
    }
}
