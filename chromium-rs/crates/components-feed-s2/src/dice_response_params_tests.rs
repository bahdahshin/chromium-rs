// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/core/browser/dice_response_params_unittest.cc`.

use super::*;

fn gaia(value: &str) -> GaiaId {
    GaiaId::new(value.to_string())
}

fn account(gaia_id: &str, email: &str, code: &str, binding: &str) -> SigninAccount {
    SigninAccount::new(
        AccountInfo::new(gaia(gaia_id), email.to_string(), 0),
        code.to_string(),
        false,
        binding.to_string(),
        false,
        String::new(),
    )
}

fn metadata(connected: Tribool, initiator: &str) -> LinkedAccountsMetadata {
    LinkedAccountsMetadata {
        primary_is_connected: connected,
        initiator_id: gaia(initiator),
    }
}

fn signin_params() -> DiceResponseParams {
    DiceResponseParams {
        data: Some(DiceData::Signin(SigninInfo::default())),
    }
}

#[test]
fn is_valid_signin() {
    let histograms = Histograms::default();
    let mut params = DiceResponseParams::default();
    assert!(!params.is_valid()); // std::monostate is not valid.

    params.data = Some(DiceData::Signin(SigninInfo::default()));
    assert!(!params.is_valid()); // Empty accounts.

    let Some(signin_info) = params.signin_info_mut() else {
        panic!("expected signin info");
    };
    signin_info.add_account(account("id", "email", "code", "binding"), &histograms);
    // One account: IsValid is true even with invalid metadata because it falls
    // back to the only account.
    assert!(params.is_valid());

    let Some(signin_info) = params.signin_info_mut() else {
        panic!("expected signin info");
    };
    signin_info.set_linked_accounts_metadata(metadata(Tribool::True, "unknown"));
    // One account: IsValid is still true because it falls back to the only
    // account even if the initiator_id in metadata doesn't match.
    assert!(params.is_valid());

    let Some(signin_info) = params.signin_info_mut() else {
        panic!("expected signin info");
    };
    signin_info.add_account(account("id2", "email2", "code2", "binding2"), &histograms);
    // Two accounts: IsValid becomes false because initiator is "unknown" and
    // cannot be resolved among multiple accounts.
    assert!(!params.is_valid());

    let Some(signin_info) = params.signin_info_mut() else {
        panic!("expected signin info");
    };
    signin_info.set_linked_accounts_metadata(metadata(Tribool::True, "id2"));
    assert!(params.is_valid());
}

#[test]
fn is_valid_signin_multiple_accounts_initiator_not_set() {
    let histograms = Histograms::default();
    let mut params = signin_params();
    let Some(signin_info) = params.signin_info_mut() else {
        panic!("expected signin info");
    };
    signin_info.add_account(account("id", "email", "code", "binding"), &histograms);
    assert!(params.is_valid());

    let Some(signin_info) = params.signin_info_mut() else {
        panic!("expected signin info");
    };
    signin_info.add_account(account("id2", "email2", "code2", "binding2"), &histograms);
    assert!(signin_info.get_initiator().is_none());
    assert!(!params.is_valid());

    // Empty Gaia id.
    let Some(signin_info) = params.signin_info_mut() else {
        panic!("expected signin info");
    };
    signin_info.set_linked_accounts_metadata(metadata(Tribool::True, ""));
    assert!(!params.is_valid());

    let Some(signin_info) = params.signin_info_mut() else {
        panic!("expected signin info");
    };
    signin_info.set_linked_accounts_metadata(metadata(Tribool::True, "id"));
    assert!(params.is_valid());
}

#[test]
fn signin_info_get_initiator() {
    let histograms = Histograms::default();
    let mut signin_info = SigninInfo::default();
    // No accounts: returns None.
    assert!(signin_info.get_initiator().is_none());

    signin_info.add_account(
        SigninAccount {
            account_info: AccountInfo::new(gaia("id1"), String::new(), 0),
            ..SigninAccount::default()
        },
        &histograms,
    );
    // One account, no initiator: returns the account.
    assert_eq!(
        signin_info.get_initiator(),
        Some(&signin_info.accounts()[0])
    );

    signin_info.add_account(
        SigninAccount {
            account_info: AccountInfo::new(gaia("id2"), String::new(), 0),
            ..SigninAccount::default()
        },
        &histograms,
    );
    // Multiple accounts, no initiator: returns None.
    assert!(signin_info.get_initiator().is_none());

    // Set initiator to account 2.
    signin_info.set_linked_accounts_metadata(metadata(Tribool::True, "id2"));
    assert_eq!(
        signin_info.get_initiator(),
        Some(&signin_info.accounts()[1])
    );

    // Set initiator to account 1.
    signin_info.set_linked_accounts_metadata(metadata(Tribool::True, "id1"));
    assert_eq!(
        signin_info.get_initiator(),
        Some(&signin_info.accounts()[0])
    );

    // Set initiator to unknown account: returns None.
    signin_info.set_linked_accounts_metadata(metadata(Tribool::True, "unknown"));
    assert!(signin_info.get_initiator().is_none());
}

#[test]
fn is_valid_signout() {
    let mut params = DiceResponseParams {
        data: Some(DiceData::Signout(SignoutInfo::default())),
    };
    assert!(!params.is_valid()); // Empty account_infos.

    let Some(signout_info) = params.signout_info_mut() else {
        panic!("expected signout info");
    };
    signout_info.account_infos.push(AccountInfo::default());
    assert!(params.is_valid());
}

#[test]
fn is_valid_enable_sync() {
    let mut params = DiceResponseParams {
        data: Some(DiceData::EnableSync(EnableSyncInfo::default())),
    };
    assert!(!params.is_valid()); // Invalid account info.

    let Some(enable_sync_info) = params.enable_sync_info_mut() else {
        panic!("expected enable sync info");
    };
    enable_sync_info.account_info.gaia_id = gaia("id");
    enable_sync_info.account_info.email = "email".to_string();
    enable_sync_info.account_info.session_index = 0;
    assert!(params.is_valid());
}

#[test]
fn add_account_records_authorization_code_sample() {
    let histograms = Histograms::default();
    let mut signin_info = SigninInfo::default();
    signin_info.add_account(account("id", "email", "code", "binding"), &histograms);
    // An account without a code, but with no_authorization_code, is valid and
    // records 0.
    let no_code = SigninAccount {
        no_authorization_code: true,
        ..account("id2", "email2", "", "binding")
    };
    signin_info.add_account(no_code, &histograms);
    // An invalid account records nothing.
    signin_info.add_account(account("id3", "email3", "", "binding"), &histograms);
    assert_eq!(
        histograms.samples("Signin.DiceAuthorizationCode"),
        vec![1, 0]
    );
}
