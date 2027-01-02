// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/account_id/account_id_literal.h`.
//!
//! The C++ class is a constexpr literal that converts to `AccountId`. The Rust
//! `GaiaId` owns a `String`, so the Gaia ID of the literal is a `&str` that is
//! copied by the conversion.

use components_user_manager_s1::account_id::{AccountId, AccountType};
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `AccountIdLiteral`: an account ID that can be a constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountIdLiteral<'a> {
    account_type: AccountType,
    user_email: &'a str,
    gaia_id: &'a str,
}

impl<'a> AccountIdLiteral<'a> {
    /// `FromUserEmail`: an account with an email and no Gaia ID.
    pub const fn from_user_email(user_email: &'a str) -> Self {
        Self::new(AccountType::Unknown, user_email, "")
    }

    /// `FromUserEmailGaiaId`: a Google account with an email and a Gaia ID.
    pub const fn from_user_email_gaia_id(user_email: &'a str, gaia_id: &'a str) -> Self {
        Self::new(AccountType::Google, user_email, gaia_id)
    }

    const fn new(account_type: AccountType, user_email: &'a str, gaia_id: &'a str) -> Self {
        Self {
            account_type,
            user_email,
            gaia_id,
        }
    }

    /// `GetUserEmail`.
    pub const fn user_email(&self) -> &'a str {
        self.user_email
    }

    /// `GetGaiaId`.
    pub const fn gaia_id(&self) -> &'a str {
        self.gaia_id
    }
}

impl From<AccountIdLiteral<'_>> for AccountId {
    /// The implicit conversion of the C++ `operator AccountId()`.
    fn from(literal: AccountIdLiteral<'_>) -> Self {
        match literal.account_type {
            AccountType::Unknown => AccountId::from_user_email(literal.user_email),
            AccountType::Google => AccountId::from_user_email_gaia_id(
                literal.user_email,
                GaiaId::new(literal.gaia_id.to_owned()),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_to_account_id() {
        let plain: AccountId = AccountIdLiteral::from_user_email("a@example.com").into();
        assert_eq!(plain, AccountId::from_user_email("a@example.com"));
        assert_eq!(plain.get_user_email(), "a@example.com");
    }
}
