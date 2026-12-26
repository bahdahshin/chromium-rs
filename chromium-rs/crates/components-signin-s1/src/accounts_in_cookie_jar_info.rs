// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/identity_manager/accounts_in_cookie_jar_info.h` and `.cc`.

use google_apis_gaia_s1::gaia_auth_util::ListedAccount;

/// The accounts that the Gaia cookie jar lists, split by state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountsInCookieJarInfo {
    accounts_are_fresh: bool,
    all_accounts: Vec<ListedAccount>,
    valid_signed_in_accounts: Vec<ListedAccount>,
    potentially_invalid_signed_in_accounts: Vec<ListedAccount>,
    signed_out_accounts: Vec<ListedAccount>,
}

impl Default for AccountsInCookieJarInfo {
    /// The C++ default: no accounts, and the accounts are fresh.
    fn default() -> AccountsInCookieJarInfo {
        AccountsInCookieJarInfo {
            accounts_are_fresh: true,
            all_accounts: Vec::new(),
            valid_signed_in_accounts: Vec::new(),
            potentially_invalid_signed_in_accounts: Vec::new(),
            signed_out_accounts: Vec::new(),
        }
    }
}

impl AccountsInCookieJarInfo {
    /// The constructor that takes the freshness and the listed accounts.
    pub fn new(accounts_are_fresh: bool, accounts: &[ListedAccount]) -> AccountsInCookieJarInfo {
        let all_accounts = accounts.to_vec();
        let potentially_invalid_signed_in_accounts = all_accounts
            .iter()
            .filter(|a| !a.signed_out)
            .cloned()
            .collect();
        let valid_signed_in_accounts = all_accounts
            .iter()
            .filter(|a| a.valid && !a.signed_out)
            .cloned()
            .collect();
        let signed_out_accounts = all_accounts
            .iter()
            .filter(|a| a.signed_out)
            .cloned()
            .collect();
        AccountsInCookieJarInfo {
            accounts_are_fresh,
            all_accounts,
            valid_signed_in_accounts,
            potentially_invalid_signed_in_accounts,
            signed_out_accounts,
        }
    }

    /// `AreAccountsFresh`.
    pub fn are_accounts_fresh(&self) -> bool {
        self.accounts_are_fresh
    }

    /// `GetAllAccounts`.
    pub fn get_all_accounts(&self) -> &[ListedAccount] {
        &self.all_accounts
    }

    /// `GetValidSignedInAccounts`.
    pub fn get_valid_signed_in_accounts(&self) -> &[ListedAccount] {
        &self.valid_signed_in_accounts
    }

    /// `GetPotentiallyInvalidSignedInAccounts`.
    pub fn get_potentially_invalid_signed_in_accounts(&self) -> &[ListedAccount] {
        &self.potentially_invalid_signed_in_accounts
    }

    /// `GetSignedInAccounts`. Same as `get_potentially_invalid_signed_in_accounts`.
    pub fn get_signed_in_accounts(&self) -> &[ListedAccount] {
        self.get_potentially_invalid_signed_in_accounts()
    }

    /// `GetSignedOutAccounts`.
    pub fn get_signed_out_accounts(&self) -> &[ListedAccount] {
        &self.signed_out_accounts
    }
}

#[cfg(test)]
mod tests {
    use google_apis_gaia_s1::core_account_id::CoreAccountId;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    use super::*;

    /// `CreateListedAccount` in the C++ test.
    fn create_listed_account(email: &str, gaia_id: &str) -> ListedAccount {
        let gaia_id = GaiaId::new(gaia_id.to_string());
        ListedAccount {
            id: CoreAccountId::from_gaia_id(&gaia_id),
            email: email.to_string(),
            gaia_id,
            raw_email: email.to_string(),
            ..ListedAccount::default()
        }
    }

    /// The fixtures of the C++ test, in their final state.
    ///
    /// The C++ constructor assigns `valid_account1_` twice, so its final value is
    /// "b@example.com" and the "a@example.com" account is never used. `valid_account2_`
    /// is never assigned, so it is the default `ListedAccount`.
    struct Fixtures {
        valid_account1: ListedAccount,
        valid_account2: ListedAccount,
        invalid_account1: ListedAccount,
        invalid_account2: ListedAccount,
        signed_out_account1: ListedAccount,
        signed_out_account2: ListedAccount,
    }

    fn fixtures() -> Fixtures {
        let valid_account1 = create_listed_account("b@example.com", "gaia_b");
        let valid_account2 = ListedAccount::default();

        let mut invalid_account1 = create_listed_account("c@example.com", "gaia_c");
        invalid_account1.valid = false;
        let mut invalid_account2 = create_listed_account("d@example.com", "gaia_d");
        invalid_account2.valid = false;

        let mut signed_out_account1 = create_listed_account("e@example.com", "gaia_e");
        signed_out_account1.signed_out = true;
        let mut signed_out_account2 = create_listed_account("f@example.com", "gaia_f");
        signed_out_account2.signed_out = true;

        Fixtures {
            valid_account1,
            valid_account2,
            invalid_account1,
            invalid_account2,
            signed_out_account1,
            signed_out_account2,
        }
    }

    #[test]
    fn accounts_filtered() {
        let f = fixtures();
        let cookies = AccountsInCookieJarInfo::new(
            false,
            &[
                f.signed_out_account1.clone(),
                f.valid_account1.clone(),
                f.invalid_account1.clone(),
                f.valid_account2.clone(),
                f.signed_out_account2.clone(),
                f.invalid_account2.clone(),
            ],
        );
        assert_eq!(
            cookies.get_all_accounts(),
            [
                f.signed_out_account1.clone(),
                f.valid_account1.clone(),
                f.invalid_account1.clone(),
                f.valid_account2.clone(),
                f.signed_out_account2.clone(),
                f.invalid_account2.clone(),
            ]
        );
        assert_eq!(
            cookies.get_valid_signed_in_accounts(),
            [f.valid_account1.clone(), f.valid_account2.clone()]
        );
        assert_eq!(
            cookies.get_potentially_invalid_signed_in_accounts(),
            [
                f.valid_account1.clone(),
                f.invalid_account1.clone(),
                f.valid_account2.clone(),
                f.invalid_account2.clone(),
            ]
        );
        assert_eq!(
            cookies.get_signed_out_accounts(),
            [f.signed_out_account1.clone(), f.signed_out_account2.clone()]
        );
    }
}
