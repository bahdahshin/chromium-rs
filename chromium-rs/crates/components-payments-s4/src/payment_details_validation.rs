// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/payment_details_validation.{h,cc}`.

use std::collections::HashSet;

use chromium_mojom::components::payments::mojom::payment_request_data::PaymentCurrencyAmount;
use components_payments_s2::payment_details::PaymentDetails;
use components_payments_s2::payment_details_modifier::PaymentDetailsModifier;
use components_payments_s2::payment_item::PaymentItem;
use components_payments_s2::payment_shipping_option::PaymentShippingOption;

use crate::payments_validators::{
    is_valid_amount_format, is_valid_currency_code_format, is_valid_error_msg_format,
};

/// `ValidateShippingOptionOrPaymentItem`. The C++ template takes a
/// `ShippingOption` or a `PaymentItem`, which have the same `amount` field.
/// Callers pass `item.amount.as_ref()`, so `None` is the null `amount`.
fn validate_shipping_option_or_payment_item(
    amount: Option<&PaymentCurrencyAmount>,
    error_message: &mut String,
) -> bool {
    let Some(amount) = amount else {
        *error_message = "Amount required".to_string();
        return false;
    };
    if amount.currency.is_empty() {
        *error_message = "Currency code required".to_string();
        return false;
    }
    if amount.value.is_empty() {
        *error_message = "Currency value required".to_string();
        return false;
    }
    if !is_valid_currency_code_format(&amount.currency, Some(&mut *error_message)) {
        return false;
    }
    if !is_valid_amount_format(&amount.value, Some(&mut *error_message)) {
        return false;
    }
    true
}

/// `ValidateDisplayItems`.
fn validate_display_items(items: &[PaymentItem], error_message: &mut String) -> bool {
    items
        .iter()
        .all(|item| validate_shipping_option_or_payment_item(item.amount.as_ref(), error_message))
}

/// `ValidateShippingOptions`: every option has a unique, non-empty id and a
/// valid amount.
fn validate_shipping_options(
    options: &[PaymentShippingOption],
    error_message: &mut String,
) -> bool {
    let mut unique_ids: HashSet<&str> = HashSet::new();
    for option in options {
        if option.id.is_empty() {
            *error_message = "ShippingOption id required".to_string();
            return false;
        }
        if unique_ids.contains(option.id.as_str()) {
            *error_message = "Duplicate shipping option identifiers are not allowed".to_string();
            return false;
        }
        unique_ids.insert(option.id.as_str());
        if !validate_shipping_option_or_payment_item(option.amount.as_ref(), error_message) {
            return false;
        }
    }
    true
}

/// `ValidatePaymentDetailsModifiers`.
fn validate_payment_details_modifiers(
    modifiers: &[PaymentDetailsModifier],
    error_message: &mut String,
) -> bool {
    if modifiers.is_empty() {
        *error_message = "Must specify at least one payment details modifier".to_string();
        return false;
    }
    for modifier in modifiers {
        if modifier.method_data.supported_method.is_empty() {
            *error_message = "Must specify payment method identifier".to_string();
            return false;
        }
        if let Some(total) = &modifier.total {
            if !validate_shipping_option_or_payment_item(total.amount.as_ref(), error_message) {
                return false;
            }
            if total
                .amount
                .as_ref()
                .is_some_and(|amount| amount.value.starts_with('-'))
            {
                *error_message = "Total amount value should be non-negative".to_string();
                return false;
            }
        }
        if !modifier.additional_display_items.is_empty()
            && !validate_display_items(&modifier.additional_display_items, error_message)
        {
            return false;
        }
    }
    true
}

/// `payments::ValidatePaymentDetails`: checks the total, the display items,
/// the shipping options, the modifiers and the error message. On failure,
/// `error_message` says why. It is left alone on success.
pub fn validate_payment_details(details: &PaymentDetails, error_message: &mut String) -> bool {
    if let Some(total) = &details.total {
        if !validate_shipping_option_or_payment_item(total.amount.as_ref(), error_message) {
            return false;
        }
        if total
            .amount
            .as_ref()
            .is_some_and(|amount| amount.value.starts_with('-'))
        {
            *error_message = "Total amount value should be non-negative".to_string();
            return false;
        }
    }
    if !details.display_items.is_empty()
        && !validate_display_items(&details.display_items, error_message)
    {
        return false;
    }
    if !details.shipping_options.is_empty()
        && !validate_shipping_options(&details.shipping_options, error_message)
    {
        return false;
    }
    if !details.modifiers.is_empty()
        && !validate_payment_details_modifiers(&details.modifiers, error_message)
    {
        return false;
    }
    is_valid_error_msg_format(&details.error, Some(&mut *error_message))
}

#[cfg(test)]
#[path = "payment_details_validation_tests.rs"]
mod tests;
