// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/payment_shipping_option.{h,cc}`.
//!
//! C++ bindings for the PaymentRequest API PaymentShippingOption. Conforms to
//! the spec at <https://w3c.github.io/browser-payment-api/#dom-paymentshippingoption>.

use chromium_base::value::{Dict, Value};
use chromium_mojom::components::payments::mojom::payment_request_data::PaymentCurrencyAmount;

use crate::payment_currency_amount::payment_currency_amount_from_value_dict;

/// The spec's names of the properties.
const AMOUNT: &str = "amount";
const ID: &str = "id";
const LABEL: &str = "label";
const SELECTED: &str = "selected";

/// Information describing a shipping option.
#[derive(Clone, Debug, PartialEq)]
pub struct PaymentShippingOption {
    /// An identifier for this option. It is unique for a given PaymentRequest.
    pub id: String,
    /// A human-readable description of the option.
    pub label: String,
    /// The monetary amount for the option. `None` only when it was reset.
    pub amount: Option<PaymentCurrencyAmount>,
    /// True for the default selected option in a sequence.
    pub selected: bool,
}

impl Default for PaymentShippingOption {
    /// `PaymentShippingOption::PaymentShippingOption()`: the amount is an empty
    /// amount, not null.
    fn default() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            amount: Some(PaymentCurrencyAmount::default()),
            selected: false,
        }
    }
}

impl PaymentShippingOption {
    /// Populates the properties of this PaymentShippingOption from `dict`.
    /// Returns true if the required values are present. `selected` is optional.
    pub fn from_value_dict(&mut self, dict: &Dict) -> bool {
        let Some(id_in) = dict.get(ID).and_then(Value::as_str) else {
            return false;
        };
        self.id = id_in.to_owned();

        let Some(label_in) = dict.get(LABEL).and_then(Value::as_str) else {
            return false;
        };
        self.label = label_in.to_owned();

        let Some(amount_dict) = dict.get(AMOUNT).and_then(Value::as_dict) else {
            return false;
        };
        let mut amount = PaymentCurrencyAmount::default();
        let parsed = payment_currency_amount_from_value_dict(amount_dict, &mut amount);
        self.amount = Some(amount);
        if !parsed {
            return false;
        }

        // Selected is optional.
        if let Some(selected) = dict.get(SELECTED).and_then(Value::as_bool) {
            self.selected = selected;
        }
        true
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

    fn expected_option() -> PaymentShippingOption {
        PaymentShippingOption {
            id: "123".to_owned(),
            label: "Ground Shipping".to_owned(),
            amount: Some(PaymentCurrencyAmount {
                currency: "BRL".to_owned(),
                value: "4,000.32".to_owned(),
            }),
            selected: true,
        }
    }

    #[test]
    fn payment_shipping_option_from_value_dict_success() {
        let expected = expected_option();

        let mut shipping_option_dict = Dict::new();
        shipping_option_dict.insert("id".to_owned(), Value::from("123"));
        shipping_option_dict.insert("label".to_owned(), Value::from("Ground Shipping"));
        shipping_option_dict.insert(
            "amount".to_owned(),
            Value::Dict(amount_dict("BRL", "4,000.32")),
        );
        shipping_option_dict.insert("selected".to_owned(), Value::Bool(true));

        let mut actual = PaymentShippingOption::default();
        assert!(actual.from_value_dict(&shipping_option_dict));
        assert_eq!(expected, actual);
    }

    #[test]
    fn payment_shipping_option_from_value_dict_failure() {
        let mut actual = PaymentShippingOption::default();
        let mut shipping_option_dict = Dict::new();

        // Id, Label, and amount are required.
        shipping_option_dict.insert("id".to_owned(), Value::from("123"));
        assert!(!actual.from_value_dict(&shipping_option_dict));
        shipping_option_dict.insert("label".to_owned(), Value::from("Ground Shipping"));
        assert!(!actual.from_value_dict(&shipping_option_dict));

        // Id must be a string.
        shipping_option_dict.insert(
            "amount".to_owned(),
            Value::Dict(amount_dict("BRL", "4,000.32")),
        );
        shipping_option_dict.insert("id".to_owned(), Value::Int(123));
        assert!(!actual.from_value_dict(&shipping_option_dict));

        // Label must be a string.
        shipping_option_dict.insert("id".to_owned(), Value::from("123"));
        shipping_option_dict.insert("label".to_owned(), Value::Int(123));
        assert!(!actual.from_value_dict(&shipping_option_dict));

        // Check for trouble with amount.
        shipping_option_dict.insert("label".to_owned(), Value::from("123"));
        shipping_option_dict.insert("amount".to_owned(), Value::from("123.49 USD"));
        assert!(!actual.from_value_dict(&shipping_option_dict));

        shipping_option_dict.insert("amount".to_owned(), Value::Dict(Dict::new()));
        assert!(!actual.from_value_dict(&shipping_option_dict));
    }

    #[test]
    fn payment_shipping_option_equality() {
        let mut shipping_option1 = PaymentShippingOption::default();
        let mut shipping_option2 = PaymentShippingOption::default();
        assert_eq!(shipping_option1, shipping_option2);

        shipping_option1.id = "a8df2".to_owned();
        assert_ne!(shipping_option1, shipping_option2);
        shipping_option2.id = "k42jk".to_owned();
        assert_ne!(shipping_option1, shipping_option2);
        shipping_option2.id = "a8df2".to_owned();
        assert_eq!(shipping_option1, shipping_option2);

        shipping_option1.label = "Overnight".to_owned();
        assert_ne!(shipping_option1, shipping_option2);
        shipping_option2.label = "Ground".to_owned();
        assert_ne!(shipping_option1, shipping_option2);
        shipping_option2.label = "Overnight".to_owned();
        assert_eq!(shipping_option1, shipping_option2);

        shipping_option1
            .amount
            .get_or_insert_with(Default::default)
            .currency = "AUD".to_owned();
        assert_ne!(shipping_option1, shipping_option2);
        shipping_option2
            .amount
            .get_or_insert_with(Default::default)
            .currency = "HKD".to_owned();
        assert_ne!(shipping_option1, shipping_option2);
        shipping_option2
            .amount
            .get_or_insert_with(Default::default)
            .currency = "AUD".to_owned();
        assert_eq!(shipping_option1, shipping_option2);

        shipping_option1.selected = true;
        assert_ne!(shipping_option1, shipping_option2);
        shipping_option2.selected = true;
        assert_eq!(shipping_option1, shipping_option2);
    }

    #[test]
    fn assign() {
        let mut shipping_option1 = PaymentShippingOption {
            id: "abc".to_owned(),
            label: "Ground".to_owned(),
            amount: None,
            ..PaymentShippingOption::default()
        };

        // All this should be overwritten.
        let mut shipping_option2 = PaymentShippingOption {
            id: "def".to_owned(),
            label: "Air".to_owned(),
            amount: Some(PaymentCurrencyAmount {
                currency: "USD".to_owned(),
                value: "50.0".to_owned(),
            }),
            selected: false,
        };
        // `clone_from` is the assignment `operator=` of the C++.
        shipping_option2.clone_from(&shipping_option1);
        assert_eq!(shipping_option2, shipping_option1);
        assert_eq!(shipping_option2.amount, None);

        // Also test with amount.
        shipping_option1.amount = Some(PaymentCurrencyAmount {
            currency: "CAD".to_owned(),
            value: "10.0".to_owned(),
        });
        shipping_option2 = shipping_option1.clone();
        assert_eq!(shipping_option2, shipping_option1);
    }
}
