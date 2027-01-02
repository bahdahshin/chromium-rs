// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/infobars/confirm_infobar_creation_allowlist.h`.
//!
//! The C++ class only says who may call its static functions, with `friend`
//! declarations. The friends are not in this crate. The pass key is a type
//! whose field is private, so that only this module can make one.

/// `base::PassKey<ConfirmInfoBarCreationAllowlist>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PassKey(());

/// `ConfirmInfoBarCreationAllowlist`: the gate for the creation of confirm
/// infobars.
#[derive(Debug)]
pub struct ConfirmInfoBarCreationAllowlist;

impl ConfirmInfoBarCreationAllowlist {
    /// `GetPassKeyForTesting`.
    pub fn get_pass_key_for_testing() -> PassKey {
        PassKey(())
    }

    /// `GetPassKey`: for the centralized framework and the permanent
    /// architectural exceptions.
    pub fn get_pass_key() -> PassKey {
        PassKey(())
    }

    /// `GetPassKeyForMigration`: for the legacy callers that are not yet
    /// migrated.
    pub fn get_pass_key_for_migration() -> PassKey {
        PassKey(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_pass_keys_are_equal() {
        assert_eq!(
            ConfirmInfoBarCreationAllowlist::get_pass_key_for_testing(),
            ConfirmInfoBarCreationAllowlist::get_pass_key()
        );
        assert_eq!(
            ConfirmInfoBarCreationAllowlist::get_pass_key(),
            ConfirmInfoBarCreationAllowlist::get_pass_key_for_migration()
        );
    }
}
