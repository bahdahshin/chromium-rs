// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/payment_method_data.{h,cc}`.

use chromium_base::value::{Dict, Value};

/// The spec's names of the properties.
const DATA: &str = "data";
const SUPPORTED_METHODS: &str = "supportedMethods";
const SUPPORTED_NETWORKS: &str = "supportedNetworks";

/// Payment method identifier and its data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentMethodData {
    /// Payment method identifier for a payment method that the merchant web
    /// site accepts.
    pub supported_method: String,
    /// A JSON-serialized object with optional information that the supported
    /// payment methods might need.
    pub data: String,
    /// When the methods include "basic-card", the networks and types that are
    /// supported.
    pub supported_networks: Vec<String>,
}

impl PaymentMethodData {
    /// Populates the properties of this PaymentMethodData from `dict`. Returns
    /// true if the required values are present.
    ///
    /// `data` is set as soon as the dictionary is present, so a failed call can
    /// leave it and `supported_networks` changed, as in the C++.
    pub fn from_value_dict(&mut self, dict: &Dict) -> bool {
        self.supported_networks.clear();

        // The value of supportedMethods should be a non-empty ASCII string.
        let Some(supported_method_in) = dict.get(SUPPORTED_METHODS).and_then(Value::as_str) else {
            return false;
        };
        if !supported_method_in.is_ascii() || supported_method_in.is_empty() {
            return false;
        }
        self.supported_method = supported_method_in.to_owned();

        // Data is optional, but if a dictionary is present, save a stringified
        // version and attempt to parse supportedNetworks.
        if let Some(data_dict) = dict.get(DATA).and_then(Value::as_dict) {
            self.data = Value::Dict(data_dict.clone()).to_json();
            if let Some(supported_networks_list) =
                data_dict.get(SUPPORTED_NETWORKS).and_then(Value::as_list)
            {
                for supported_network in supported_networks_list {
                    let Some(network) = supported_network.as_str() else {
                        return false;
                    };
                    if !network.is_ascii() {
                        return false;
                    }
                    self.supported_networks.push(network.to_owned());
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_value_success_supported_methods_string() {
        let expected = PaymentMethodData {
            supported_method: "basic-card".to_owned(),
            data: "{\"supportedNetworks\":[\"mastercard\"]}".to_owned(),
            supported_networks: vec!["mastercard".to_owned()],
        };

        let mut data_dict = Dict::new();
        data_dict.insert(
            SUPPORTED_NETWORKS.to_owned(),
            Value::List(vec![Value::from("mastercard")]),
        );
        let mut method_data_dict = Dict::new();
        method_data_dict.insert(SUPPORTED_METHODS.to_owned(), Value::from("basic-card"));
        method_data_dict.insert(DATA.to_owned(), Value::Dict(data_dict));

        let mut actual = PaymentMethodData::default();
        assert!(actual.from_value_dict(&method_data_dict));
        assert_eq!(expected, actual);
    }

    #[test]
    fn from_value_failure() {
        let mut actual = PaymentMethodData::default();

        // At least one supported method is required.
        let mut method_data_dict = Dict::new();
        assert!(!actual.from_value_dict(&method_data_dict));

        // The value in the supported methods list must be a string.
        method_data_dict.insert(
            SUPPORTED_METHODS.to_owned(),
            Value::List(vec![Value::Int(13)]),
        );
        assert!(!actual.from_value_dict(&method_data_dict));

        // The value in the supported methods list must be a non-empty string.
        method_data_dict.insert(
            SUPPORTED_METHODS.to_owned(),
            Value::List(vec![Value::from("")]),
        );
        assert!(!actual.from_value_dict(&method_data_dict));

        // The value in the supported methods must be a string.
        method_data_dict.insert(SUPPORTED_METHODS.to_owned(), Value::Int(13));
        assert!(!actual.from_value_dict(&method_data_dict));

        // The value in the supported methods must be a non-empty string.
        method_data_dict.insert(SUPPORTED_METHODS.to_owned(), Value::from(""));
        assert!(!actual.from_value_dict(&method_data_dict));

        // Supported network list must include ASCII strings.
        method_data_dict.insert(
            SUPPORTED_METHODS.to_owned(),
            Value::from("some finance thing"),
        );
        let mut data_dict = Dict::new();
        data_dict.insert(
            SUPPORTED_NETWORKS.to_owned(),
            Value::List(vec![Value::Int(123_456)]),
        );
        method_data_dict.insert(DATA.to_owned(), Value::Dict(data_dict));
        assert!(!actual.from_value_dict(&method_data_dict));

        // A non-ASCII network is rejected too: "Тест" in UTF-8.
        if let Some(Value::Dict(data)) = method_data_dict.get_mut(DATA) {
            data.insert(
                SUPPORTED_NETWORKS.to_owned(),
                Value::List(vec![Value::from("Тест")]),
            );
        }
        assert!(!actual.from_value_dict(&method_data_dict));
    }

    #[test]
    fn equality() {
        let mut method_data1 = PaymentMethodData::default();
        let mut method_data2 = PaymentMethodData::default();
        assert_eq!(method_data1, method_data2);

        method_data1.supported_method = "basic-card".to_owned();
        assert_ne!(method_data1, method_data2);
        method_data2.supported_method = "http://bobpay.test".to_owned();
        assert_ne!(method_data1, method_data2);
        method_data2.supported_method = "basic-card".to_owned();
        assert_eq!(method_data1, method_data2);

        method_data1.data = "{merchantId: '123456'}".to_owned();
        assert_ne!(method_data1, method_data2);
        method_data2.data = "{merchantId: '9999-88'}".to_owned();
        assert_ne!(method_data1, method_data2);
        method_data2.data = "{merchantId: '123456'}".to_owned();
        assert_eq!(method_data1, method_data2);

        let supported_networks1 = vec!["visa".to_owned()];
        method_data1.supported_networks = supported_networks1.clone();
        assert_ne!(method_data1, method_data2);
        method_data2.supported_networks = vec!["jcb".to_owned()];
        assert_ne!(method_data1, method_data2);
        method_data2.supported_networks = supported_networks1;
        assert_eq!(method_data1, method_data2);
    }
}
