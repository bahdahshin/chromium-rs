// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/identity/extension_token_key.{h,cc}`.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use components_signin_s5::account_info::CoreAccountInfo;

/// `extensions::ExtensionTokenKey`: the extension, the account and the scopes
/// of an OAuth2 token.
///
/// The C++ has `operator<` only. The Rust type also has `Ord`, which orders by
/// the same key, and `Eq` which is equal to "neither is less than the other".
/// The comparison uses the account ID, not the e-mail address.
#[derive(Clone, Debug)]
pub struct ExtensionTokenKey {
    pub extension_id: String,
    pub account_info: CoreAccountInfo,
    pub scopes: BTreeSet<String>,
}

impl ExtensionTokenKey {
    /// `ExtensionTokenKey(extension_id, account_info, scopes)`.
    pub fn new(
        extension_id: &str,
        account_info: &CoreAccountInfo,
        scopes: &BTreeSet<String>,
    ) -> Self {
        Self {
            extension_id: extension_id.to_owned(),
            account_info: account_info.clone(),
            scopes: scopes.clone(),
        }
    }

    /// `operator<`: compares `(extension_id, account_info.account_id, scopes)`
    /// lexicographically.
    pub fn less_than(&self, rhs: &Self) -> bool {
        self.cmp(rhs) == Ordering::Less
    }
}

impl PartialEq for ExtensionTokenKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for ExtensionTokenKey {}

impl PartialOrd for ExtensionTokenKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ExtensionTokenKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.extension_id
            .cmp(&other.extension_id)
            .then_with(|| {
                self.account_info
                    .account_id
                    .cmp(&other.account_info.account_id)
            })
            .then_with(|| self.scopes.cmp(&other.scopes))
    }
}

#[cfg(test)]
mod tests {
    use google_apis_gaia_s1::core_account_id::CoreAccountId;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    use super::*;

    fn account(gaia: &str, email: &str) -> CoreAccountInfo {
        let gaia_id = GaiaId::new(gaia.to_owned());
        CoreAccountInfo {
            account_id: CoreAccountId::from_gaia_id(&gaia_id),
            gaia: gaia_id,
            email: email.to_owned(),
            is_under_advanced_protection: false,
        }
    }

    fn scopes(values: &[&str]) -> BTreeSet<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn ordering() {
        let extension_ids = ["ext_id_1", "ext_id_2"];
        let user_1 = account("user_id_1", "user_email_1");
        let user_2 = account("user_id_2", "user_email_2");
        let user_infos = [user_1, user_2];
        let scopesets = [scopes(&["a", "b"]), scopes(&["a"]), scopes(&[])];

        let mut keys = Vec::new();
        for extension_id in extension_ids {
            for user_info in &user_infos {
                for scopes in &scopesets {
                    keys.push(ExtensionTokenKey::new(extension_id, user_info, scopes));
                }
            }
        }

        // A key is not less than itself.
        for key in &keys {
            assert!(!key.less_than(key));
        }

        // The comparison establishes an ordering.
        keys.sort();
        for (index, first) in keys.iter().enumerate() {
            for second in &keys[index + 1..] {
                assert!(first.less_than(second));
                assert!(!second.less_than(first));
            }
        }
    }

    #[test]
    fn ignores_email_and_compares_scopes_last() {
        let same_id_other_email = account("user_id_1", "other@example.com");
        let base = account("user_id_1", "user_email_1");
        let key = ExtensionTokenKey::new("ext", &base, &scopes(&["a"]));
        let other = ExtensionTokenKey::new("ext", &same_id_other_email, &scopes(&["a"]));
        assert!(!key.less_than(&other));
        assert!(!other.less_than(&key));

        let wider = ExtensionTokenKey::new("ext", &base, &scopes(&["a", "b"]));
        assert!(key.less_than(&wider));
    }
}
