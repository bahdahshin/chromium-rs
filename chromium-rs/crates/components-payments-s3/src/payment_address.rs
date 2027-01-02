// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/core/payment_address.h` and `payment_address.cc`.

use chromium_base::value::{Dict, Value};
use chromium_mojom::components::payments::mojom::payment_request_data::PaymentAddress;

const ADDRESS_ADDRESS_LINE: &str = "addressLine";
const ADDRESS_CITY: &str = "city";
const ADDRESS_COUNTRY: &str = "country";
const ADDRESS_DEPENDENT_LOCALITY: &str = "dependentLocality";
const ADDRESS_ORGANIZATION: &str = "organization";
const ADDRESS_PHONE: &str = "phone";
const ADDRESS_POSTAL_CODE: &str = "postalCode";
const ADDRESS_RECIPIENT: &str = "recipient";
const ADDRESS_REGION: &str = "region";
const ADDRESS_SORTING_CODE: &str = "sortingCode";

/// `payments::PaymentAddressToValueDict`: the address as a dictionary with
/// the PaymentRequest field names. Empty address lines are left out.
pub fn payment_address_to_value_dict(address: &PaymentAddress) -> Dict {
    let mut result = Dict::new();
    result.insert(
        ADDRESS_COUNTRY.to_string(),
        Value::String(address.country.clone()),
    );
    let address_line_list: Vec<Value> = address
        .address_line
        .iter()
        .filter(|line| !line.is_empty())
        .map(|line| Value::String(line.clone()))
        .collect();
    result.insert(
        ADDRESS_ADDRESS_LINE.to_string(),
        Value::List(address_line_list),
    );
    result.insert(
        ADDRESS_REGION.to_string(),
        Value::String(address.region.clone()),
    );
    result.insert(
        ADDRESS_CITY.to_string(),
        Value::String(address.city.clone()),
    );
    result.insert(
        ADDRESS_DEPENDENT_LOCALITY.to_string(),
        Value::String(address.dependent_locality.clone()),
    );
    result.insert(
        ADDRESS_POSTAL_CODE.to_string(),
        Value::String(address.postal_code.clone()),
    );
    result.insert(
        ADDRESS_SORTING_CODE.to_string(),
        Value::String(address.sorting_code.clone()),
    );
    result.insert(
        ADDRESS_ORGANIZATION.to_string(),
        Value::String(address.organization.clone()),
    );
    result.insert(
        ADDRESS_RECIPIENT.to_string(),
        Value::String(address.recipient.clone()),
    );
    result.insert(
        ADDRESS_PHONE.to_string(),
        Value::String(address.phone.clone()),
    );
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_equality() {
        let mut address1 = PaymentAddress::default();
        let mut address2 = PaymentAddress::default();
        assert_eq!(address1, address2);

        address1.country = "Madagascar".to_string();
        assert_ne!(address1, address2);
        address2.country = "Monaco".to_string();
        assert_ne!(address1, address2);
        address2.country = "Madagascar".to_string();
        assert_eq!(address1, address2);

        let address_line1 = vec!["123 Main St.".to_string(), "Apartment B".to_string()];
        address1.address_line = address_line1.clone();
        assert_ne!(address1, address2);
        address2.address_line = vec!["123 Main St.".to_string(), "Apartment C".to_string()];
        assert_ne!(address1, address2);
        address2.address_line = address_line1;
        assert_eq!(address1, address2);

        address1.region = "Quebec".to_string();
        assert_ne!(address1, address2);
        address2.region = "Newfoundland and Labrador".to_string();
        assert_ne!(address1, address2);
        address2.region = "Quebec".to_string();
        assert_eq!(address1, address2);

        address1.city = "Timbuktu".to_string();
        assert_ne!(address1, address2);
        address2.city = "Timbuk 3".to_string();
        assert_ne!(address1, address2);
        address2.city = "Timbuktu".to_string();
        assert_eq!(address1, address2);

        address1.dependent_locality = "Manhattan".to_string();
        assert_ne!(address1, address2);
        address2.dependent_locality = "Queens".to_string();
        assert_ne!(address1, address2);
        address2.dependent_locality = "Manhattan".to_string();
        assert_eq!(address1, address2);

        address1.postal_code = "90210".to_string();
        assert_ne!(address1, address2);
        address2.postal_code = "89049".to_string();
        assert_ne!(address1, address2);
        address2.postal_code = "90210".to_string();
        assert_eq!(address1, address2);

        address1.sorting_code = "14390".to_string();
        assert_ne!(address1, address2);
        address2.sorting_code = "09341".to_string();
        assert_ne!(address1, address2);
        address2.sorting_code = "14390".to_string();
        assert_eq!(address1, address2);

        address1.organization = "The Willy Wonka Candy Company".to_string();
        assert_ne!(address1, address2);
        address2.organization = "Sears".to_string();
        assert_ne!(address1, address2);
        address2.organization = "The Willy Wonka Candy Company".to_string();
        assert_eq!(address1, address2);

        address1.recipient = "Veruca Salt".to_string();
        assert_ne!(address1, address2);
        address2.recipient = "Veronica Mars".to_string();
        assert_ne!(address1, address2);
        address2.recipient = "Veruca Salt".to_string();
        assert_eq!(address1, address2);

        address1.phone = "888-867-5309".to_string();
        assert_ne!(address1, address2);
        address2.phone = "800-984-3672".to_string();
        assert_ne!(address1, address2);
        address2.phone = "888-867-5309".to_string();
        assert_eq!(address1, address2);
    }

    #[test]
    fn value_dict_skips_empty_address_lines() {
        let address = PaymentAddress {
            country: "US".to_string(),
            address_line: vec!["".to_string(), "1 Main St.".to_string()],
            ..Default::default()
        };
        let dict = payment_address_to_value_dict(&address);
        assert_eq!(dict.get("country"), Some(&Value::String("US".to_string())));
        assert_eq!(
            dict.get("addressLine"),
            Some(&Value::List(vec![Value::String("1 Main St.".to_string())]))
        );
        assert_eq!(dict.len(), 10);
    }
}
