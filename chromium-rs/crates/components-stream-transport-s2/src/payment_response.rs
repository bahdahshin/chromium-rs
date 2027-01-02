// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/payment_response.{h,cc}`.
//!
//! The response of a payment request: the payment method that the user chose,
//! the details of that method, and the shipping and payer data the user gave.
//!
//! Differences from the C++: `PaymentAddressPtr` is the `Option` of the mojom
//! `PaymentAddress`, which is how the Rust mojom bindings carry a nullable
//! struct. The C++ `operator==` compares exactly the fields that the struct has,
//! so the derived `PartialEq` is the same comparison.

use chromium_mojom::components::payments::mojom::payment_request_data::PaymentAddress;

/// `payments::PaymentResponse`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaymentResponse {
    /// The same ID present in the original PaymentRequest.
    pub payment_request_id: String,
    /// The payment method identifier for the payment method that the user
    /// selected to fulfil the transaction.
    pub method_name: String,
    /// The json-serialized stringified details of the payment method. Used by
    /// the merchant to process the transaction and determine successful fund
    /// transfer.
    pub details: String,
    /// If request_shipping was set to true in the PaymentOptions passed to the
    /// PaymentRequest constructor, this will be the full and final shipping
    /// address chosen by the user.
    pub shipping_address: Option<PaymentAddress>,
    /// If the request_shipping flag was set to true in the PaymentOptions passed
    /// to the PaymentRequest constructor, this will be the id attribute of the
    /// selected shipping option.
    pub shipping_option: String,
    /// If the request_payer_name flag was set to true in the PaymentOptions
    /// passed to the PaymentRequest constructor, this will be the name provided
    /// by the user.
    pub payer_name: String16,
    /// If the request_payer_email flag was set to true in the PaymentOptions
    /// passed to the PaymentRequest constructor, this will be the email address
    /// chosen by the user.
    pub payer_email: String16,
    /// If the request_payer_phone flag was set to true in the PaymentOptions
    /// passed to the PaymentRequest constructor, this will be the phone number
    /// chosen by the user.
    pub payer_phone: String16,
}

/// `std::u16string`: the UTF-16 text of the payer fields.
pub type String16 = Vec<u16>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payment_response_equality() {
        let mut response1 = PaymentResponse::default();
        let mut response2 = PaymentResponse::default();
        assert_eq!(response1, response2);

        response1.method_name = "Visa".to_string();
        assert_ne!(response1, response2);
        response2.method_name = "Mastercard".to_string();
        assert_ne!(response1, response2);
        response2.method_name = "Visa".to_string();
        assert_eq!(response1, response2);

        let stringified_card_response1 = "{ \"cardNumber\": \"4111111111111111\", \"cardSecurityCode\": \"111\", \"cardholderName\": \"John Doe\", \"expiryMonth\": \"12\", \"expiryYear\": \"2020\" }";
        let stringified_card_response2 = "{ \"cardNumber\": \"4111111111111111\", \"cardSecurityCode\": \"333\", \"cardholderName\": \"John Doe\", \"expiryMonth\": \"12\", \"expiryYear\": \"2020\" }";
        response1.details = stringified_card_response1.to_string();
        assert_ne!(response1, response2);
        response2.details = stringified_card_response2.to_string();
        assert_ne!(response1, response2);
        response2.details = stringified_card_response1.to_string();
        assert_eq!(response1, response2);
    }
}
