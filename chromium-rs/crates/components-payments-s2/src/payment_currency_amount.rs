// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/payment_currency_amount.{h,cc}`.
//!
//! C++ bindings for the PaymentRequest API PaymentCurrencyAmount. Conforms to
//! the spec at <https://w3c.github.io/browser-payment-api/#dom-paymentcurrencyamount>.

use chromium_base::value::{Dict, Value};
use chromium_mojom::components::payments::mojom::payment_request_data::PaymentCurrencyAmount;

/// The spec's names of the properties.
const CURRENCY: &str = "currency";
const VALUE: &str = "value";

/// Populates the properties of `amount` from `dictionary_value`. Returns true
/// if the required values are present.
///
/// `currency` is written before `value` is looked up, so a failed call can
/// leave `amount.currency` changed, as in the C++.
pub fn payment_currency_amount_from_value_dict(
    dictionary_value: &Dict,
    amount: &mut PaymentCurrencyAmount,
) -> bool {
    let Some(currency) = dictionary_value.get(CURRENCY).and_then(Value::as_str) else {
        return false;
    };
    amount.currency = currency.to_owned();

    let Some(value) = dictionary_value.get(VALUE).and_then(Value::as_str) else {
        return false;
    };
    amount.value = value.to_owned();
    true
}

/// Creates a dictionary with the properties of `amount`.
pub fn payment_currency_amount_to_value_dict(amount: &PaymentCurrencyAmount) -> Dict {
    let mut result = Dict::new();
    result.insert(CURRENCY.to_owned(), Value::from(amount.currency.as_str()));
    result.insert(VALUE.to_owned(), Value::from(amount.value.as_str()));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict_with(currency: Value, value: Value) -> Dict {
        let mut dict = Dict::new();
        dict.insert(CURRENCY.to_owned(), currency);
        dict.insert(VALUE.to_owned(), value);
        dict
    }

    #[test]
    fn payment_currency_amount_from_value_dict_success() {
        let expected = PaymentCurrencyAmount {
            currency: "AUD".to_owned(),
            value: "-438.23".to_owned(),
        };
        let amount_dict = dict_with(Value::from("AUD"), Value::from("-438.23"));

        let mut actual = PaymentCurrencyAmount::default();
        assert!(payment_currency_amount_from_value_dict(
            &amount_dict,
            &mut actual
        ));
        assert_eq!(expected, actual);
        assert!(payment_currency_amount_from_value_dict(
            &amount_dict,
            &mut actual
        ));
        assert_eq!(expected, actual);
    }

    #[test]
    fn payment_currency_amount_from_value_dict_failure() {
        let mut actual = PaymentCurrencyAmount::default();

        // Both a currency and a value are required.
        let mut amount_dict = Dict::new();
        assert!(!payment_currency_amount_from_value_dict(
            &amount_dict,
            &mut actual
        ));

        // Both values must be strings.
        amount_dict.insert(CURRENCY.to_owned(), Value::Int(842));
        amount_dict.insert(VALUE.to_owned(), Value::from("-438.23"));
        assert!(!payment_currency_amount_from_value_dict(
            &amount_dict,
            &mut actual
        ));

        amount_dict.insert(CURRENCY.to_owned(), Value::from("NZD"));
        amount_dict.insert(VALUE.to_owned(), Value::Double(-438.23));
        assert!(!payment_currency_amount_from_value_dict(
            &amount_dict,
            &mut actual
        ));
    }

    #[test]
    fn payment_currency_amount_equality() {
        let mut currency_amount1 = PaymentCurrencyAmount::default();
        let mut currency_amount2 = PaymentCurrencyAmount::default();
        assert_eq!(currency_amount1, currency_amount2);

        currency_amount1.currency = "HKD".to_owned();
        assert_ne!(currency_amount1, currency_amount2);
        currency_amount2.currency = "USD".to_owned();
        assert_ne!(currency_amount1, currency_amount2);
        currency_amount2.currency = "HKD".to_owned();
        assert_eq!(currency_amount1, currency_amount2);

        currency_amount1.value = "49.89".to_owned();
        assert_ne!(currency_amount1, currency_amount2);
        currency_amount2.value = "49.99".to_owned();
        assert_ne!(currency_amount1, currency_amount2);
        currency_amount2.value = "49.89".to_owned();
        assert_eq!(currency_amount1, currency_amount2);
    }

    #[test]
    fn empty_payment_currency_amount_dictionary() {
        let expected_value = dict_with(Value::from(""), Value::from(""));
        let payment_currency_amount = PaymentCurrencyAmount::default();
        assert_eq!(
            expected_value,
            payment_currency_amount_to_value_dict(&payment_currency_amount)
        );
    }

    #[test]
    fn populated_currency_amount_dictionary() {
        let expected_value = dict_with(Value::from("AUD"), Value::from("-438.23"));
        let payment_currency_amount = PaymentCurrencyAmount {
            currency: "AUD".to_owned(),
            value: "-438.23".to_owned(),
        };
        assert_eq!(
            expected_value,
            payment_currency_amount_to_value_dict(&payment_currency_amount)
        );
    }

    /// The C++ fuzz test `FromValueDictDoesNotCrash` with a few fixed inputs
    /// in place of the random ones.
    #[test]
    fn from_value_dict_does_not_crash() {
        let inputs = [
            Dict::new(),
            dict_with(Value::Null, Value::Bool(true)),
            dict_with(Value::from("\u{0}"), Value::from("\u{fffd}")),
            dict_with(Value::List(vec![Value::Int(1)]), Value::Dict(Dict::new())),
        ];
        for input in &inputs {
            let mut amount = PaymentCurrencyAmount::default();
            let _ = payment_currency_amount_from_value_dict(input, &mut amount);
        }
    }
}
