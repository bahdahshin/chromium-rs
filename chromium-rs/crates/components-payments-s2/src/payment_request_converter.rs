// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/content/payment_request_converter.{h,cc}`.
//!
//! Converts the Mojo structs of the PaymentRequest API into the `payments`
//! types of this crate.
//!
//! `chromium-mojom` does not generate `third_party/blink/public/mojom/payments/
//! payment_request.mojom`, so the structs that these functions read are in the
//! [`mojom`] module of this file, with the fields that the conversion uses.

use crate::payment_details::PaymentDetails;
use crate::payment_details_modifier::PaymentDetailsModifier;
use crate::payment_item::PaymentItem;
use crate::payment_method_data::PaymentMethodData;
use crate::payment_shipping_option::PaymentShippingOption;

/// The blink PaymentRequest Mojo types that this file converts. A `None` field
/// is a null pointer in the C++ `...Ptr` type.
pub mod mojom {
    use chromium_mojom::components::payments::mojom::payment_request_data::PaymentCurrencyAmount;

    /// `payments::mojom::PaymentItem`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PaymentItem {
        pub label: String,
        pub amount: Option<PaymentCurrencyAmount>,
        pub pending: bool,
    }

    /// `payments::mojom::PaymentShippingOption`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PaymentShippingOption {
        pub id: String,
        pub label: String,
        pub amount: Option<PaymentCurrencyAmount>,
        pub selected: bool,
    }

    /// `payments::mojom::BasicCardNetwork`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum BasicCardNetwork {
        Amex,
        Diners,
        Discover,
        Jcb,
        Mastercard,
        Mir,
        Unionpay,
        Visa,
    }

    /// `payments::mojom::PaymentMethodData`, the fields that the conversion uses.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PaymentMethodData {
        pub supported_method: String,
        pub supported_networks: Vec<BasicCardNetwork>,
    }

    /// `payments::mojom::PaymentDetailsModifier`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PaymentDetailsModifier {
        pub total: Option<PaymentItem>,
        pub additional_display_items: Vec<PaymentItem>,
        pub method_data: Option<PaymentMethodData>,
    }

    /// `payments::mojom::PaymentDetails`, the fields that the conversion uses.
    /// A list that is `None` is ignored by `PaymentRequest.UpdateWith()`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PaymentDetails {
        pub total: Option<PaymentItem>,
        pub display_items: Option<Vec<PaymentItem>>,
        pub shipping_options: Option<Vec<PaymentShippingOption>>,
        pub modifiers: Option<Vec<PaymentDetailsModifier>>,
        pub error: String,
        pub id: Option<String>,
    }
}

/// `ConvertPaymentItem`. A null amount leaves the default amount, as the C++
/// `PaymentItem()` constructor does.
fn convert_payment_item(item_entry: &mojom::PaymentItem) -> PaymentItem {
    let mut item = PaymentItem {
        label: item_entry.label.clone(),
        ..PaymentItem::default()
    };
    if let Some(amount) = &item_entry.amount {
        item.amount = Some(amount.clone());
    }
    item.pending = item_entry.pending;
    item
}

/// `ConvertPaymentDetailsModifier`.
fn convert_payment_details_modifier(
    modifier_entry: &mojom::PaymentDetailsModifier,
) -> PaymentDetailsModifier {
    let mut modifier = PaymentDetailsModifier::default();
    if let Some(total) = &modifier_entry.total {
        modifier.total = Some(convert_payment_item(total));
    }
    modifier.additional_display_items = modifier_entry
        .additional_display_items
        .iter()
        .map(convert_payment_item)
        .collect();
    if let Some(method_data) = &modifier_entry.method_data {
        modifier.method_data = convert_payment_method_data(method_data);
    }
    modifier
}

/// `ConvertPaymentShippingOption`.
fn convert_payment_shipping_option(
    option_entry: &mojom::PaymentShippingOption,
) -> PaymentShippingOption {
    let mut option = PaymentShippingOption {
        id: option_entry.id.clone(),
        label: option_entry.label.clone(),
        ..PaymentShippingOption::default()
    };
    if let Some(amount) = &option_entry.amount {
        option.amount = Some(amount.clone());
    }
    option.selected = option_entry.selected;
    option
}

/// `GetBasicCardNetworkName`: the name of a basic card network, as the
/// merchant writes it.
pub fn get_basic_card_network_name(network: mojom::BasicCardNetwork) -> &'static str {
    match network {
        mojom::BasicCardNetwork::Amex => "amex",
        mojom::BasicCardNetwork::Diners => "diners",
        mojom::BasicCardNetwork::Discover => "discover",
        mojom::BasicCardNetwork::Jcb => "jcb",
        mojom::BasicCardNetwork::Mastercard => "mastercard",
        mojom::BasicCardNetwork::Mir => "mir",
        mojom::BasicCardNetwork::Unionpay => "unionpay",
        mojom::BasicCardNetwork::Visa => "visa",
    }
}

/// `ConvertPaymentMethodData`. Transfers the supported basic card networks.
pub fn convert_payment_method_data(
    method_data_entry: &mojom::PaymentMethodData,
) -> PaymentMethodData {
    PaymentMethodData {
        supported_method: method_data_entry.supported_method.clone(),
        supported_networks: method_data_entry
            .supported_networks
            .iter()
            .map(|network| get_basic_card_network_name(*network).to_owned())
            .collect(),
        ..PaymentMethodData::default()
    }
}

/// `ConvertPaymentDetails`.
pub fn convert_payment_details(details_entry: &mojom::PaymentDetails) -> PaymentDetails {
    let mut details = PaymentDetails::default();
    if let Some(total) = &details_entry.total {
        details.total = Some(convert_payment_item(total));
    }
    if let Some(display_items) = &details_entry.display_items {
        details.display_items = display_items.iter().map(convert_payment_item).collect();
    } else {
        details.display_items.clear();
    }
    if let Some(shipping_options) = &details_entry.shipping_options {
        details.shipping_options = shipping_options
            .iter()
            .map(convert_payment_shipping_option)
            .collect();
    }
    if let Some(modifiers) = &details_entry.modifiers {
        details.modifiers = modifiers
            .iter()
            .map(convert_payment_details_modifier)
            .collect();
    } else {
        details.modifiers.clear();
    }
    details.error = details_entry.error.clone();
    if let Some(id) = &details_entry.id {
        details.id = id.clone();
    }
    details
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::components::payments::mojom::payment_request_data::PaymentCurrencyAmount;

    #[test]
    fn network_names() {
        use mojom::BasicCardNetwork as N;
        let names = [
            (N::Amex, "amex"),
            (N::Diners, "diners"),
            (N::Discover, "discover"),
            (N::Jcb, "jcb"),
            (N::Mastercard, "mastercard"),
            (N::Mir, "mir"),
            (N::Unionpay, "unionpay"),
            (N::Visa, "visa"),
        ];
        for (network, name) in names {
            assert_eq!(get_basic_card_network_name(network), name);
        }
    }

    #[test]
    fn convert_method_data_keeps_networks_in_order() {
        let entry = mojom::PaymentMethodData {
            supported_method: "basic-card".to_owned(),
            supported_networks: vec![mojom::BasicCardNetwork::Visa, mojom::BasicCardNetwork::Mir],
        };
        let converted = convert_payment_method_data(&entry);
        assert_eq!(converted.supported_method, "basic-card");
        assert_eq!(converted.supported_networks, ["visa", "mir"]);
        assert_eq!(converted.data, "");
    }

    #[test]
    fn null_amount_keeps_default_amount() {
        let entry = mojom::PaymentItem {
            label: "Total".to_owned(),
            amount: None,
            pending: true,
        };
        let item = convert_payment_item(&entry);
        assert_eq!(item.amount, Some(PaymentCurrencyAmount::default()));
        assert!(item.pending);
    }

    #[test]
    fn convert_payment_details_copies_fields() {
        let amount = PaymentCurrencyAmount {
            currency: "USD".to_owned(),
            value: "1.00".to_owned(),
        };
        let entry = mojom::PaymentDetails {
            total: Some(mojom::PaymentItem {
                label: "Total".to_owned(),
                amount: Some(amount.clone()),
                pending: false,
            }),
            display_items: None,
            shipping_options: Some(vec![mojom::PaymentShippingOption {
                id: "std".to_owned(),
                label: "Standard".to_owned(),
                amount: Some(amount.clone()),
                selected: true,
            }]),
            modifiers: None,
            error: "oops".to_owned(),
            id: Some("42".to_owned()),
        };
        let details = convert_payment_details(&entry);
        let total = details.total.clone().unwrap_or_default();
        assert_eq!(total.label, "Total");
        assert_eq!(total.amount, Some(amount.clone()));
        assert!(details.display_items.is_empty());
        assert_eq!(details.shipping_options.len(), 1);
        assert_eq!(details.shipping_options[0].id, "std");
        assert!(details.shipping_options[0].selected);
        assert!(details.modifiers.is_empty());
        assert_eq!(details.error, "oops");
        assert_eq!(details.id, "42");
    }

    #[test]
    fn convert_payment_details_without_id_or_total() {
        let entry = mojom::PaymentDetails::default();
        let details = convert_payment_details(&entry);
        assert_eq!(details, PaymentDetails::default());
    }

    #[test]
    fn convert_modifier_with_method_data() {
        let entry = mojom::PaymentDetailsModifier {
            total: None,
            additional_display_items: vec![mojom::PaymentItem {
                label: "Fee".to_owned(),
                amount: None,
                pending: false,
            }],
            method_data: Some(mojom::PaymentMethodData {
                supported_method: "basic-card".to_owned(),
                supported_networks: vec![mojom::BasicCardNetwork::Jcb],
            }),
        };
        let modifier = convert_payment_details_modifier(&entry);
        assert_eq!(modifier.method_data.supported_method, "basic-card");
        assert_eq!(modifier.method_data.supported_networks, ["jcb"]);
        assert_eq!(modifier.additional_display_items.len(), 1);
        assert_eq!(modifier.additional_display_items[0].label, "Fee");
        assert!(modifier.total.is_none());
    }
}
