// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/content/payment_details_converter.h` and `.cc`.
//!
//! The blink payment mojom types (`payments::mojom::PaymentDetails` and the
//! types it uses, and `PaymentRequestDetailsUpdate`) are not in any crate, so
//! the fields the converter reads are mirrored here. The mojom types that
//! already exist are reused.

use chromium_mojom::components::payments::mojom::payment_request_data::{
    AddressErrors, PaymentCurrencyAmount,
};

/// `payments::mojom::PaymentItem`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentItem {
    pub label: String,
    pub amount: PaymentCurrencyAmount,
    pub pending: bool,
}

/// `payments::mojom::PaymentShippingOption`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentShippingOption {
    pub id: String,
    pub label: String,
    pub amount: PaymentCurrencyAmount,
    pub selected: bool,
}

/// `payments::mojom::PaymentMethodData`, the part the converter reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentMethodData {
    pub supported_method: String,
    pub stringified_data: String,
}

/// `payments::mojom::PaymentDetailsModifier`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentDetailsModifier {
    pub total: Option<PaymentItem>,
    pub additional_display_items: Vec<PaymentItem>,
    pub method_data: PaymentMethodData,
}

/// `payments::mojom::PaymentDetails`: what the merchant passes to
/// `updateWith()`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentDetails {
    pub total: Option<PaymentItem>,
    pub display_items: Option<Vec<PaymentItem>>,
    pub shipping_options: Option<Vec<PaymentShippingOption>>,
    pub modifiers: Option<Vec<PaymentDetailsModifier>>,
    pub error: String,
    pub shipping_address_errors: Option<AddressErrors>,
    pub id: Option<String>,
    pub stringified_payment_method_errors: Option<String>,
}

/// `payments::mojom::PaymentHandlerMethodData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentHandlerMethodData {
    pub method_name: String,
    pub stringified_data: Option<String>,
}

/// `payments::mojom::PaymentHandlerModifier`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentHandlerModifier {
    pub total: Option<PaymentCurrencyAmount>,
    pub method_data: PaymentHandlerMethodData,
}

/// `payments::mojom::PaymentRequestDetailsUpdate`: what is sent to the
/// payment handler.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentRequestDetailsUpdate {
    pub total: Option<PaymentCurrencyAmount>,
    pub shipping_options: Option<Vec<PaymentShippingOption>>,
    pub modifiers: Option<Vec<PaymentHandlerModifier>>,
    pub error: String,
    pub stringified_payment_method_errors: Option<String>,
    pub shipping_address_errors: Option<AddressErrors>,
}

/// `PaymentDetailsConverter`. It has no state, so it is a set of functions.
pub struct PaymentDetailsConverter;

impl PaymentDetailsConverter {
    /// `ConvertToPaymentRequestDetailsUpdate`: converts and redacts `details`
    /// from the merchant's `updateWith(details)` call into the data sent to the
    /// payment handler.
    ///
    /// Shipping related information is redacted when `handles_shipping` is
    /// false. `method_checker` is called with each modifier's supported method
    /// and returns whether that method is valid. Modifiers whose method is not
    /// valid are dropped.
    pub fn convert_to_payment_request_details_update(
        details: &PaymentDetails,
        handles_shipping: bool,
        method_checker: &dyn Fn(&str) -> bool,
    ) -> PaymentRequestDetailsUpdate {
        let mut response = PaymentRequestDetailsUpdate {
            error: details.error.clone(),
            stringified_payment_method_errors: details.stringified_payment_method_errors.clone(),
            ..Default::default()
        };

        if handles_shipping {
            response.shipping_address_errors = details.shipping_address_errors.clone();
        }
        if let Some(total) = &details.total {
            response.total = Some(total.amount.clone());
        }
        if let Some(modifiers) = &details.modifiers {
            let mut converted = Vec::new();
            for merchant in modifiers {
                if !method_checker(&merchant.method_data.supported_method) {
                    continue;
                }
                converted.push(PaymentHandlerModifier {
                    total: merchant.total.as_ref().map(|total| total.amount.clone()),
                    method_data: PaymentHandlerMethodData {
                        method_name: merchant.method_data.supported_method.clone(),
                        stringified_data: Some(merchant.method_data.stringified_data.clone()),
                    },
                });
            }
            response.modifiers = Some(converted);
        }
        if handles_shipping {
            if let Some(options) = &details.shipping_options {
                response.shipping_options = Some(options.clone());
            }
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amount(currency: &str, value: &str) -> PaymentCurrencyAmount {
        PaymentCurrencyAmount {
            currency: currency.to_owned(),
            value: value.to_owned(),
        }
    }

    fn item(label: &str, value: &str) -> PaymentItem {
        PaymentItem {
            label: label.to_owned(),
            amount: amount("USD", value),
            pending: false,
        }
    }

    fn accept_all(_method: &str) -> bool {
        true
    }

    #[test]
    fn copies_total_errors_and_the_error_string() {
        let details = PaymentDetails {
            total: Some(item("Total", "10.00")),
            error: "bad".to_owned(),
            stringified_payment_method_errors: Some("{}".to_owned()),
            ..Default::default()
        };
        let update = PaymentDetailsConverter::convert_to_payment_request_details_update(
            &details,
            false,
            &accept_all,
        );
        assert_eq!(update.total, Some(amount("USD", "10.00")));
        assert_eq!(update.error, "bad");
        assert_eq!(
            update.stringified_payment_method_errors.as_deref(),
            Some("{}")
        );
        assert_eq!(update.modifiers, None);
    }

    #[test]
    fn shipping_is_redacted_when_not_handled() {
        let details = PaymentDetails {
            shipping_address_errors: Some(AddressErrors {
                city: "city error".to_owned(),
                ..Default::default()
            }),
            shipping_options: Some(vec![PaymentShippingOption {
                id: "std".to_owned(),
                ..Default::default()
            }]),
            ..Default::default()
        };
        let redacted = PaymentDetailsConverter::convert_to_payment_request_details_update(
            &details,
            false,
            &accept_all,
        );
        assert_eq!(redacted.shipping_address_errors, None);
        assert_eq!(redacted.shipping_options, None);

        let handled = PaymentDetailsConverter::convert_to_payment_request_details_update(
            &details,
            true,
            &accept_all,
        );
        assert_eq!(
            handled.shipping_address_errors.map(|e| e.city),
            Some("city error".to_owned())
        );
        assert_eq!(handled.shipping_options.map(|o| o.len()), Some(1));
    }

    #[test]
    fn modifiers_with_invalid_methods_are_dropped() {
        let details = PaymentDetails {
            modifiers: Some(vec![
                PaymentDetailsModifier {
                    total: Some(item("Modifier", "2.00")),
                    additional_display_items: Vec::new(),
                    method_data: PaymentMethodData {
                        supported_method: "basic-card".to_owned(),
                        stringified_data: "{\"a\":1}".to_owned(),
                    },
                },
                PaymentDetailsModifier {
                    total: None,
                    additional_display_items: Vec::new(),
                    method_data: PaymentMethodData {
                        supported_method: "unknown".to_owned(),
                        stringified_data: String::new(),
                    },
                },
            ]),
            ..Default::default()
        };
        let only_basic = |method: &str| method == "basic-card";
        let update = PaymentDetailsConverter::convert_to_payment_request_details_update(
            &details,
            false,
            &only_basic,
        );
        assert_eq!(
            update.modifiers,
            Some(vec![PaymentHandlerModifier {
                total: Some(amount("USD", "2.00")),
                method_data: PaymentHandlerMethodData {
                    method_name: "basic-card".to_owned(),
                    stringified_data: Some("{\"a\":1}".to_owned()),
                },
            }])
        );
    }

    #[test]
    fn empty_modifier_list_is_kept_as_empty() {
        let details = PaymentDetails {
            modifiers: Some(Vec::new()),
            ..Default::default()
        };
        let update = PaymentDetailsConverter::convert_to_payment_request_details_update(
            &details,
            false,
            &accept_all,
        );
        assert_eq!(update.modifiers, Some(Vec::new()));
    }
}
