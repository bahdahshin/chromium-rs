// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/payments/bank_account.h`
//! and `.cc`.

use super::payment_instrument::{PaymentInstrument, PaymentRail};
use crate::dense_set::DenseSet;
use url_s2::gurl::GURL;

/// `BankAccount::AccountType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccountType {
    #[default]
    Unknown = 0,
    Checking = 1,
    Savings = 2,
    Current = 3,
    Salary = 4,
    TransactingAccount = 5,
}

/// Details for a user's bank account. This data is synced from Google payments.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BankAccount {
    // The name of the bank to which the account belongs to. This is not
    // localized.
    bank_name: String,
    // The account number suffix used to identify the bank account.
    account_number_suffix: String,
    // The type of bank account.
    account_type: AccountType,
    // Fields common for all types of payment instruments.
    payment_instrument: PaymentInstrument,
}

impl BankAccount {
    /// The constructor. The payment rail is always `kPix`.
    pub fn new(
        instrument_id: i64,
        nickname: String,
        display_icon_url: GURL,
        bank_name: String,
        account_number_suffix: String,
        account_type: AccountType,
    ) -> Self {
        Self {
            bank_name,
            account_number_suffix,
            account_type,
            payment_instrument: PaymentInstrument::new(
                instrument_id,
                nickname,
                display_icon_url,
                DenseSet::from_values([PaymentRail::Pix]),
                false,
                DenseSet::default(),
            ),
        }
    }

    /// `payment_instrument()`.
    pub fn payment_instrument(&self) -> &PaymentInstrument {
        &self.payment_instrument
    }

    /// `bank_name()`.
    pub fn bank_name(&self) -> &str {
        &self.bank_name
    }

    /// `account_number_suffix()`.
    pub fn account_number_suffix(&self) -> &str {
        &self.account_number_suffix
    }

    /// `account_type()`.
    pub fn account_type(&self) -> AccountType {
        self.account_type
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn verify_all_fields() {
        let bank_account = BankAccount::new(
            100,
            "nickname".to_string(),
            gurl("http://www.example.com"),
            "bank_name".to_string(),
            "account_number_suffix".to_string(),
            AccountType::Checking,
        );
        assert_eq!(bank_account.payment_instrument().instrument_id(), 100);
        assert_eq!(bank_account.bank_name(), "bank_name");
        assert_eq!(
            bank_account.account_number_suffix(),
            "account_number_suffix"
        );
        assert_eq!(bank_account.payment_instrument().nickname(), "nickname");
        assert_eq!(
            gurl("http://www.example.com"),
            *bank_account.payment_instrument().display_icon_url()
        );
        assert_eq!(AccountType::Checking, bank_account.account_type());
        assert!(bank_account
            .payment_instrument()
            .is_supported(PaymentRail::Pix));
    }
}
