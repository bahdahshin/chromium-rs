// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/account_manager_core/account.h` and `account.cc`.

use std::fmt;

use google_apis_gaia_s1::gaia_id::GaiaId;

/// `account_manager::AccountType`. The value 2 was used for the deprecated
/// `kActiveDirectory` type.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccountType {
    /// Gaia account (aka Google account) - including enterprise and consumer
    /// accounts.
    Gaia = 1,
}

impl fmt::Display for AccountType {
    /// `operator<<(std::ostream&, const AccountType&)`. The C++ checks that the
    /// type is `kGaia`, and this enum has no other value.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AccountType::Gaia => f.write_str("Gaia"),
        }
    }
}

/// `account_manager::AccountKey`: identifies an account.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AccountKey {
    // The fields are in the order of the C++ class, which the ordering uses.
    id: String,
    account_type: AccountType,
}

impl AccountKey {
    /// `AccountKey(const std::string& id, AccountType type)`. `id` cannot be
    /// empty.
    pub fn new(id: &str, account_type: AccountType) -> Self {
        debug_assert!(!id.is_empty());
        Self {
            id: id.to_owned(),
            account_type,
        }
    }

    /// `AccountKey::FromGaiaId()`: a key for `AccountType::kGaia`.
    pub fn from_gaia_id(gaia_id: &GaiaId) -> Self {
        Self::new(gaia_id.as_str(), AccountType::Gaia)
    }

    /// `id()`: the obfuscated GAIA id for `AccountType::kGaia`.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// `account_type()`.
    pub fn account_type(&self) -> AccountType {
        self.account_type
    }
}

impl fmt::Display for AccountKey {
    /// `operator<<(std::ostream&, const AccountKey&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{ id: {}, account_type: {} }}",
            self.id, self.account_type
        )
    }
}

/// `account_manager::Account`: an account and its email.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Account {
    /// A unique identifier for this account.
    pub key: AccountKey,
    /// The raw, un-canonicalized email id for this account.
    pub raw_email: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_from_gaia_id_and_display() {
        let gaia_id = GaiaId::new("1234567890".to_owned());
        let key = AccountKey::from_gaia_id(&gaia_id);
        assert_eq!(key.id(), "1234567890");
        assert_eq!(key.account_type(), AccountType::Gaia);
        assert_eq!(key.to_string(), "{ id: 1234567890, account_type: Gaia }");
    }

    #[test]
    fn keys_order_by_id_then_type() {
        let a = AccountKey::new("a", AccountType::Gaia);
        let b = AccountKey::new("b", AccountType::Gaia);
        assert!(a < b);
        let account = Account {
            key: a.clone(),
            raw_email: "A@example.com".to_owned(),
        };
        assert_eq!(account.clone(), account);
    }
}
