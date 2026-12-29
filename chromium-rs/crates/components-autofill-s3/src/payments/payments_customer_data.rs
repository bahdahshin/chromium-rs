// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_customer_data.h`.

/// `PaymentsCustomerData`: the data of a Google Payments customer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentsCustomerData {
    /// The identifier by which a Google Payments account is identified.
    pub customer_id: String,
}

impl PaymentsCustomerData {
    /// `explicit PaymentsCustomerData(const std::string& customer_id)`.
    pub fn new(customer_id: &str) -> Self {
        Self {
            customer_id: customer_id.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equality_compares_the_customer_id() {
        assert_eq!(
            PaymentsCustomerData::new("1"),
            PaymentsCustomerData::new("1")
        );
        assert_ne!(
            PaymentsCustomerData::new("1"),
            PaymentsCustomerData::new("2")
        );
    }
}
