// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/payment_details.{h,cc}`.
//!
//! C++ bindings for the PaymentRequest API PaymentDetails. Conforms to the spec
//! at <https://w3c.github.io/payment-request/#payment-details-dictionaries>.

use chromium_base::value::{Dict, Value};

use crate::payment_details_modifier::PaymentDetailsModifier;
use crate::payment_item::PaymentItem;
use crate::payment_shipping_option::PaymentShippingOption;

/// The spec's names of the properties.
const ADDITIONAL_DISPLAY_ITEMS: &str = "additionalDisplayItems";
const DISPLAY_ITEMS: &str = "displayItems";
const ERROR: &str = "error";
const ID: &str = "id";
const MODIFIERS: &str = "modifiers";
const SHIPPING_OPTIONS: &str = "shippingOptions";
const TOTAL: &str = "total";

/// Details about the requested transaction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaymentDetails {
    /// The unique free-form identifier for this payment request.
    pub id: String,
    /// The total amount of the payment request.
    pub total: Option<PaymentItem>,
    /// Line items that the user agent may display.
    pub display_items: Vec<PaymentItem>,
    /// The shipping options. Empty when the merchant cannot ship to the current
    /// shipping address.
    pub shipping_options: Vec<PaymentShippingOption>,
    /// Modifiers for particular payment method identifiers.
    pub modifiers: Vec<PaymentDetailsModifier>,
    /// If non-empty, the error message to display when the payment request is
    /// updated using updateWith.
    pub error: String,
}

impl PaymentDetails {
    /// Populates the properties of this PaymentDetails from `dict`. Returns true
    /// if the required values are present. If `requires_total` is true, the
    /// total must be present.
    ///
    /// `display_items`, `shipping_options` and `modifiers` are cleared first.
    /// On failure the values parsed before the bad entry stay, as in the C++.
    pub fn from_value_dict(&mut self, dict: &Dict, requires_total: bool) -> bool {
        self.display_items.clear();
        self.shipping_options.clear();
        self.modifiers.clear();

        // ID is optional.
        if let Some(specified_id) = dict.get(ID).and_then(Value::as_str) {
            self.id = specified_id.to_owned();
        }

        let total_dict = dict.get(TOTAL).and_then(Value::as_dict);
        if total_dict.is_none() && requires_total {
            return false;
        }
        if let Some(total_dict) = total_dict {
            // As in the C++, `total` is replaced before it is parsed, so a
            // failed parse leaves the partly parsed item in place.
            let total = self.total.insert(PaymentItem::default());
            if !total.from_value_dict(total_dict) {
                return false;
            }
        }

        if let Some(display_items_list) = dict.get(DISPLAY_ITEMS).and_then(Value::as_list) {
            for entry in display_items_list {
                let mut payment_item = PaymentItem::default();
                let Some(entry_dict) = entry.as_dict() else {
                    return false;
                };
                if !payment_item.from_value_dict(entry_dict) {
                    return false;
                }
                self.display_items.push(payment_item);
            }
        }

        if let Some(shipping_options_list) = dict.get(SHIPPING_OPTIONS).and_then(Value::as_list) {
            for entry in shipping_options_list {
                let mut shipping_option = PaymentShippingOption::default();
                let Some(entry_dict) = entry.as_dict() else {
                    return false;
                };
                if !shipping_option.from_value_dict(entry_dict) {
                    return false;
                }
                self.shipping_options.push(shipping_option);
            }
        }

        if let Some(modifiers_list) = dict.get(MODIFIERS).and_then(Value::as_list) {
            for element in modifiers_list {
                let Some(modifier_dict) = element.as_dict() else {
                    return false;
                };
                let mut modifier = PaymentDetailsModifier::default();
                if !modifier.method_data.from_value_dict(modifier_dict) {
                    return false;
                }
                if let Some(modifier_total_dict) = modifier_dict.get(TOTAL).and_then(Value::as_dict)
                {
                    let mut total = PaymentItem::default();
                    if !total.from_value_dict(modifier_total_dict) {
                        return false;
                    }
                    modifier.total = Some(total);
                }
                if let Some(additional_list) = modifier_dict
                    .get(ADDITIONAL_DISPLAY_ITEMS)
                    .and_then(Value::as_list)
                {
                    for additional in additional_list {
                        let Some(additional_dict) = additional.as_dict() else {
                            return false;
                        };
                        let mut additional_display_item = PaymentItem::default();
                        if !additional_display_item.from_value_dict(additional_dict) {
                            return false;
                        }
                        modifier
                            .additional_display_items
                            .push(additional_display_item);
                    }
                }
                self.modifiers.push(modifier);
            }
        }

        // Error is optional.
        if let Some(specified_error) = dict.get(ERROR).and_then(Value::as_str) {
            self.error = specified_error.to_owned();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payment_shipping_option::PaymentShippingOption;
    use chromium_mojom::components::payments::mojom::payment_request_data::PaymentCurrencyAmount;

    fn amount_dict(currency: &str, value: &str) -> Dict {
        let mut dict = Dict::new();
        dict.insert("currency".to_owned(), Value::from(currency));
        dict.insert("value".to_owned(), Value::from(value));
        dict
    }

    fn item_dict(label: &str, currency: &str, value: &str) -> Dict {
        let mut dict = Dict::new();
        dict.insert("label".to_owned(), Value::from(label));
        dict.insert(
            "amount".to_owned(),
            Value::Dict(amount_dict(currency, value)),
        );
        dict
    }

    #[test]
    fn payment_details_from_value_success_dict() {
        let mut expected = PaymentDetails {
            error: "Error in details".to_owned(),
            ..PaymentDetails::default()
        };
        let mut details_dict = Dict::new();
        details_dict.insert("error".to_owned(), Value::from("Error in details"));

        let mut actual = PaymentDetails::default();
        assert!(actual.from_value_dict(&details_dict, false));
        assert_eq!(expected, actual);

        expected.total = Some(PaymentItem {
            label: "TOTAL".to_owned(),
            amount: Some(PaymentCurrencyAmount {
                currency: "GBP".to_owned(),
                value: "6.66".to_owned(),
            }),
            pending: false,
        });
        details_dict.insert(
            "total".to_owned(),
            Value::Dict(item_dict("TOTAL", "GBP", "6.66")),
        );

        let display1 = PaymentItem {
            label: "Handling".to_owned(),
            amount: Some(PaymentCurrencyAmount {
                currency: "GBP".to_owned(),
                value: "1.23".to_owned(),
            }),
            pending: true,
        };
        expected.display_items.push(display1.clone());
        let mut display_item = item_dict("Handling", "GBP", "1.23");
        display_item.insert("pending".to_owned(), Value::Bool(true));
        details_dict.insert(
            "displayItems".to_owned(),
            Value::List(vec![Value::Dict(display_item)]),
        );

        expected.shipping_options.push(PaymentShippingOption {
            id: "Post office".to_owned(),
            label: "Post office, one-week ground".to_owned(),
            amount: Some(PaymentCurrencyAmount {
                currency: "USD".to_owned(),
                value: "5.0".to_owned(),
            }),
            selected: false,
        });
        let mut shipping_option = Dict::new();
        shipping_option.insert("id".to_owned(), Value::from("Post office"));
        shipping_option.insert(
            "label".to_owned(),
            Value::from("Post office, one-week ground"),
        );
        shipping_option.insert("amount".to_owned(), Value::Dict(amount_dict("USD", "5.0")));
        details_dict.insert(
            "shippingOptions".to_owned(),
            Value::List(vec![Value::Dict(shipping_option)]),
        );

        assert!(actual.from_value_dict(&details_dict, false));
        assert_eq!(expected, actual);
        assert!(actual.from_value_dict(&details_dict, true));
        assert_eq!(expected, actual);

        // Test specifying ID.
        details_dict.insert("id".to_owned(), Value::from("1234"));
        expected.id = "1234".to_owned();
        assert!(actual.from_value_dict(&details_dict, false));
        assert_eq!(expected, actual);

        // Test without total when not requiring it.
        let mut actual2 = PaymentDetails::default();
        expected.total = None;
        details_dict.remove("total");
        assert!(actual2.from_value_dict(&details_dict, false));
        assert_eq!(expected, actual2);
    }

    #[test]
    fn payment_details_from_value_failure_dict() {
        let mut details_dict = Dict::new();
        details_dict.insert("error".to_owned(), Value::from("Error in details"));
        let mut actual = PaymentDetails::default();
        assert!(!actual.from_value_dict(&details_dict, true));

        // Invalid total.
        details_dict.insert("total".to_owned(), Value::Dict(Dict::new()));
        assert!(!actual.from_value_dict(&details_dict, false));
        details_dict.remove("total");

        // Invalid display item.
        details_dict.insert(
            "displayItems".to_owned(),
            Value::List(vec![Value::from("huh")]),
        );
        assert!(!actual.from_value_dict(&details_dict, false));
        details_dict.remove("displayItems");

        // Invalid shipping option.
        details_dict.insert(
            "shippingOptions".to_owned(),
            Value::List(vec![Value::from("nonsense")]),
        );
        assert!(!actual.from_value_dict(&details_dict, false));
        details_dict.remove("shippingOptions");

        // Invalid modifiers.
        details_dict.insert(
            "modifiers".to_owned(),
            Value::List(vec![Value::from("not a payment method dict")]),
        );
        assert!(!actual.from_value_dict(&details_dict, false));

        // Invalid modifier total.
        let mut payment_method = Dict::new();
        payment_method.insert("supportedMethods".to_owned(), Value::from("MuenterCard"));
        payment_method.insert("total".to_owned(), Value::Dict(Dict::new()));
        details_dict.insert(
            "modifiers".to_owned(),
            Value::List(vec![Value::Dict(payment_method.clone())]),
        );
        assert!(!actual.from_value_dict(&details_dict, false));
        payment_method.remove("total");

        // Invalid additional_display_item in modifiers.
        payment_method.insert(
            "additionalDisplayItems".to_owned(),
            Value::List(vec![Value::from("not a payment item")]),
        );
        details_dict.insert(
            "modifiers".to_owned(),
            Value::List(vec![Value::Dict(payment_method)]),
        );
        assert!(!actual.from_value_dict(&details_dict, false));
    }

    #[test]
    fn payment_details_equality() {
        let mut details1 = PaymentDetails::default();
        let mut details2 = PaymentDetails::default();
        assert_eq!(details1, details2);

        details1.id = "12345".to_owned();
        assert_ne!(details1, details2);
        details2.id = "54321".to_owned();
        assert_ne!(details1, details2);
        details2.id = details1.id.clone();
        assert_eq!(details1, details2);

        details1.total = Some(PaymentItem {
            label: "Total".to_owned(),
            ..PaymentItem::default()
        });
        assert_ne!(details1, details2);
        details2.total = Some(PaymentItem {
            label: "Shipping".to_owned(),
            ..PaymentItem::default()
        });
        assert_ne!(details1, details2);
        details2.total = Some(PaymentItem {
            label: "Total".to_owned(),
            ..PaymentItem::default()
        });
        assert_eq!(details1, details2);

        details1.error = "Foo".to_owned();
        assert_ne!(details1, details2);
        details2.error = "Bar".to_owned();
        assert_ne!(details1, details2);
        details2.error = "Foo".to_owned();
        assert_eq!(details1, details2);

        let payment_item = PaymentItem {
            label: "Tax".to_owned(),
            ..PaymentItem::default()
        };
        let display_items1 = vec![payment_item.clone()];
        details1.display_items = display_items1.clone();
        assert_ne!(details1, details2);
        details2.display_items = vec![payment_item.clone(), payment_item];
        assert_ne!(details1, details2);
        details2.display_items = display_items1;
        assert_eq!(details1, details2);

        let shipping_option = PaymentShippingOption {
            label: "Overnight".to_owned(),
            ..PaymentShippingOption::default()
        };
        let shipping_options1 = vec![shipping_option.clone()];
        details1.shipping_options = shipping_options1.clone();
        assert_ne!(details1, details2);
        details2.shipping_options = vec![shipping_option.clone(), shipping_option];
        assert_ne!(details1, details2);
        details2.shipping_options = shipping_options1;
        assert_eq!(details1, details2);

        let details_modifier = PaymentDetailsModifier {
            total: Some(PaymentItem {
                label: "Total".to_owned(),
                ..PaymentItem::default()
            }),
            ..PaymentDetailsModifier::default()
        };
        details1.modifiers.push(details_modifier.clone());
        assert_ne!(details1, details2);
        details2.modifiers.push(details_modifier);
        assert_eq!(details1, details2);
    }

    #[test]
    fn failed_total_keeps_partly_parsed_item_as_in_cpp() {
        // The total has a label, but its amount has no currency, so parsing
        // fails after the label was read. The C++ keeps that partial item.
        let mut total_dict = Dict::new();
        total_dict.insert("label".to_owned(), Value::from("TOTAL"));
        let mut amount_dict = Dict::new();
        amount_dict.insert("value".to_owned(), Value::from("6.66"));
        total_dict.insert("amount".to_owned(), Value::Dict(amount_dict));
        let mut details_dict = Dict::new();
        details_dict.insert("total".to_owned(), Value::Dict(total_dict));

        let mut actual = PaymentDetails::default();
        assert!(!actual.from_value_dict(&details_dict, false));
        let total = actual.total.expect("total is set before it is parsed");
        assert_eq!(total.label, "TOTAL");
    }
}
