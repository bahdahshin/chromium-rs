// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `account_utils`. The C++ tests use `IdentityTestEnvironment`; the
//! fake below holds the primary account, the refresh tokens in a persistent
//! error state and the cookie jar, and answers the calls of the trait.

use super::*;
use google_apis_gaia_s1::gaia_id::GaiaId;
use url_parse_s1::gurl;

/// `signin::GetTestGaiaIdForEmail`.
fn test_gaia_id_for_email(email: &str) -> GaiaId {
    GaiaId::new(format!("gaia_id_for_{email}").replace('@', "_"))
}

/// The identity manager of one test. It has no account until one is made.
#[derive(Default)]
struct FakeIdentityManager {
    /// The primary account, which has a refresh token. `None` if there is none.
    primary: Option<CoreAccountInfo>,
    /// The accounts whose refresh token is in a persistent error state.
    persistent_error_accounts: Vec<CoreAccountId>,
    /// The accounts of the cookie jar, in order.
    cookie_jar: Vec<ListedAccount>,
}

impl FakeIdentityManager {
    /// `MakePrimaryAccountAvailable`: makes the primary account and returns it.
    fn make_primary_account_available(&mut self, email: &str) -> CoreAccountInfo {
        let gaia = test_gaia_id_for_email(email);
        let info = CoreAccountInfo {
            account_id: CoreAccountId::from_gaia_id(&gaia),
            gaia,
            email: email.to_string(),
            is_under_advanced_protection: false,
        };
        self.primary = Some(info.clone());
        info
    }

    /// `SetCookieAccounts`. Each entry is the email, the Gaia ID and whether
    /// the account is signed out on the web.
    fn set_cookie_accounts(&mut self, accounts: &[(&str, GaiaId, bool)]) {
        self.cookie_jar = accounts
            .iter()
            .map(|(email, gaia_id, signed_out)| ListedAccount {
                id: CoreAccountId::from_gaia_id(gaia_id),
                email: email.to_string(),
                gaia_id: gaia_id.clone(),
                signed_out: *signed_out,
                ..Default::default()
            })
            .collect();
    }

    /// `UpdatePersistentErrorOfRefreshTokenForAccount` with a persistent error.
    fn set_persistent_error(&mut self, account_id: &CoreAccountId) {
        self.persistent_error_accounts.push(account_id.clone());
    }
}

impl IdentityManagerForAccountUtils for FakeIdentityManager {
    fn get_primary_account_info(&self) -> CoreAccountInfo {
        self.primary.clone().unwrap_or_default()
    }

    fn get_primary_account_id(&self) -> CoreAccountId {
        self.primary
            .as_ref()
            .map(|info| info.account_id.clone())
            .unwrap_or_default()
    }

    fn has_primary_account_with_refresh_token(&self) -> bool {
        self.primary.is_some()
    }

    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool {
        self.persistent_error_accounts.contains(account_id)
    }

    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
        AccountsInCookieJarInfo::new(true, &self.cookie_jar)
    }
}

fn gaia(text: &str) -> GaiaId {
    GaiaId::new(text.to_string())
}

/// The cookie jar with the primary account and one secondary account.
fn primary_and_secondary_in_cookie_jar(im: &mut FakeIdentityManager, primary: &CoreAccountInfo) {
    im.set_cookie_accounts(&[
        (primary.email.as_str(), primary.gaia.clone(), false),
        (
            "secondary@example.com",
            test_gaia_id_for_email("secondary@example.com"),
            false,
        ),
    ]);
}

#[test]
fn get_primary_account_info_from_profile_no_primary_account() {
    let im = FakeIdentityManager::default();
    let account_info = get_primary_account_info_from_profile(Some(&im));
    assert!(account_info.is_empty());
}

#[test]
fn get_primary_account_info_from_profile_returns_primary_account() {
    let mut im = FakeIdentityManager::default();
    let expected_primary_account = im.make_primary_account_available("primary@example.com");
    let primary_account = get_primary_account_info_from_profile(Some(&im));
    assert_eq!(
        primary_account.account_id,
        expected_primary_account.account_id
    );
    assert_eq!(primary_account.gaia, expected_primary_account.gaia);
    assert_eq!(primary_account.email, expected_primary_account.email);
}

#[test]
fn get_primary_account_info_from_profile_null_identity_manager() {
    let account_info = get_primary_account_info_from_profile::<FakeIdentityManager>(None);
    assert!(account_info.is_empty());
}

#[test]
fn get_account_from_cookie_jar_no_accounts() {
    let im = FakeIdentityManager::default();
    let account = get_account_from_cookie_jar(Some(&im), &gurl("https://google.com"));
    assert!(account.is_none());
}

#[test]
fn get_account_from_cookie_jar_no_index_returns_first_account() {
    let mut im = FakeIdentityManager::default();
    let primary_account_info = im.make_primary_account_available("primary@example.com");
    primary_and_secondary_in_cookie_jar(&mut im, &primary_account_info);

    let account = get_account_from_cookie_jar(Some(&im), &gurl("https://google.com"));
    let account = account.expect("the first account");
    assert_eq!(account.gaia_id, primary_account_info.gaia);
}

#[test]
fn get_account_from_cookie_jar_with_index_returns_correct_account() {
    let mut im = FakeIdentityManager::default();
    let primary_account_info = im.make_primary_account_available("primary@example.com");
    primary_and_secondary_in_cookie_jar(&mut im, &primary_account_info);

    let account = get_account_from_cookie_jar(Some(&im), &gurl("https://google.com?authuser=1"));
    let account = account.expect("the second account");
    assert_eq!(
        account.gaia_id,
        test_gaia_id_for_email("secondary@example.com")
    );
}

#[test]
fn get_account_from_cookie_jar_out_of_bounds_index() {
    let mut im = FakeIdentityManager::default();
    let primary_account_info = im.make_primary_account_available("primary@example.com");
    primary_and_secondary_in_cookie_jar(&mut im, &primary_account_info);

    let account = get_account_from_cookie_jar(Some(&im), &gurl("https://google.com?authuser=2"));
    assert!(account.is_none());
}

#[test]
fn is_url_for_primary_account_no_primary_account() {
    // No primary account available.
    let im = FakeIdentityManager::default();
    assert!(!is_url_for_primary_account(
        Some(&im),
        &gurl("https://google.com")
    ));
}

#[test]
fn is_url_for_primary_account_single_account_matches() {
    let mut im = FakeIdentityManager::default();
    let primary_account_info = im.make_primary_account_available("primary@example.com");
    im.set_cookie_accounts(&[(
        primary_account_info.email.as_str(),
        primary_account_info.gaia.clone(),
        false,
    )]);

    assert!(is_url_for_primary_account(
        Some(&im),
        &gurl("https://google.com")
    ));
}

#[test]
fn is_url_for_primary_account_multiple_accounts_no_index_ambiguous() {
    let mut im = FakeIdentityManager::default();
    let primary_account_info = im.make_primary_account_available("primary@example.com");
    primary_and_secondary_in_cookie_jar(&mut im, &primary_account_info);

    // No authuser or /u/ index, so it should be considered for the primary
    // account.
    assert!(is_url_for_primary_account(
        Some(&im),
        &gurl("https://google.com")
    ));
}

#[test]
fn is_url_for_primary_account_multiple_accounts_index0_matches_primary() {
    let mut im = FakeIdentityManager::default();
    let primary_account_info = im.make_primary_account_available("primary@example.com");
    primary_and_secondary_in_cookie_jar(&mut im, &primary_account_info);

    assert!(is_url_for_primary_account(
        Some(&im),
        &gurl("https://google.com?authuser=0")
    ));
}

#[test]
fn is_url_for_primary_account_multiple_accounts_index1_does_not_match_primary() {
    let mut im = FakeIdentityManager::default();
    let primary_account_info = im.make_primary_account_available("primary@example.com");
    primary_and_secondary_in_cookie_jar(&mut im, &primary_account_info);

    assert!(!is_url_for_primary_account(
        Some(&im),
        &gurl("https://google.com?authuser=1")
    ));
}

#[test]
fn is_url_for_primary_account_multiple_accounts_out_of_bounds_index() {
    let mut im = FakeIdentityManager::default();
    let primary_account_info = im.make_primary_account_available("primary@example.com");
    primary_and_secondary_in_cookie_jar(&mut im, &primary_account_info);

    assert!(!is_url_for_primary_account(
        Some(&im),
        &gurl("https://google.com?authuser=2")
    ));
}

#[test]
fn is_url_for_primary_account_multiple_accounts_path_index0_matches_primary() {
    let mut im = FakeIdentityManager::default();
    let primary_account_info = im.make_primary_account_available("primary@example.com");
    primary_and_secondary_in_cookie_jar(&mut im, &primary_account_info);

    assert!(is_url_for_primary_account(
        Some(&im),
        &gurl("https://google.com/u/0/test")
    ));
}

#[test]
fn is_url_for_primary_account_multiple_accounts_path_index1_does_not_match_primary() {
    let mut im = FakeIdentityManager::default();
    let primary_account_info = im.make_primary_account_available("primary@example.com");
    primary_and_secondary_in_cookie_jar(&mut im, &primary_account_info);

    assert!(!is_url_for_primary_account(
        Some(&im),
        &gurl("https://google.com/u/1/test")
    ));
}

#[test]
fn is_user_signed_in_to_web_browser_and_web_accounts() {
    let mut im = FakeIdentityManager::default();
    let primary_account_info = im.make_primary_account_available("primary@example.com");
    im.set_cookie_accounts(&[(
        primary_account_info.email.as_str(),
        primary_account_info.gaia.clone(),
        false,
    )]);

    assert!(is_user_signed_in_to_web(
        Some(&im),
        &gurl("https://google.com/u/0/test")
    ));
}

#[test]
fn is_user_signed_in_to_web_web_only() {
    let mut im = FakeIdentityManager::default();
    im.set_cookie_accounts(&[(
        "primary@example.com",
        test_gaia_id_for_email("primary@example.com"),
        false,
    )]);

    assert!(is_user_signed_in_to_web(
        Some(&im),
        &gurl("https://google.com/u/0/test")
    ));
}

#[test]
fn is_user_signed_in_to_web_no_accounts() {
    let im = FakeIdentityManager::default();
    assert!(!is_user_signed_in_to_web(
        Some(&im),
        &gurl("https://google.com/u/0/test")
    ));
}

#[test]
fn cookie_jar_contains_primary_account_no_primary_account() {
    // No primary account, empty cookie jar.
    let mut im = FakeIdentityManager::default();
    assert!(!cookie_jar_contains_primary_account(Some(&im)));

    // No primary account, non-empty cookie jar.
    im.set_cookie_accounts(&[("test@example.com", gaia("test_gaia"), false)]);
    assert!(!cookie_jar_contains_primary_account(Some(&im)));
}

#[test]
fn cookie_jar_contains_primary_account_empty_cookie_jar() {
    let mut im = FakeIdentityManager::default();
    im.make_primary_account_available("primary@example.com");
    im.set_cookie_accounts(&[]);

    assert!(!cookie_jar_contains_primary_account(Some(&im)));
}

#[test]
fn cookie_jar_contains_primary_account_other_account_in_cookie_jar() {
    let mut im = FakeIdentityManager::default();
    im.make_primary_account_available("primary@example.com");
    im.set_cookie_accounts(&[("other@example.com", gaia("other_gaia"), false)]);

    assert!(!cookie_jar_contains_primary_account(Some(&im)));
}

#[test]
fn cookie_jar_contains_primary_account_matches_primary_account() {
    let mut im = FakeIdentityManager::default();
    let primary_account = im.make_primary_account_available("primary@example.com");
    im.set_cookie_accounts(&[(
        primary_account.email.as_str(),
        primary_account.gaia.clone(),
        false,
    )]);

    assert!(cookie_jar_contains_primary_account(Some(&im)));
}

#[test]
fn cookie_jar_contains_primary_account_matches_primary_account_in_mixed_jar() {
    let mut im = FakeIdentityManager::default();
    let primary_account = im.make_primary_account_available("primary@example.com");
    im.set_cookie_accounts(&[
        ("other@example.com", gaia("other_gaia"), false),
        (
            primary_account.email.as_str(),
            primary_account.gaia.clone(),
            false,
        ),
    ]);

    assert!(cookie_jar_contains_primary_account(Some(&im)));
}

#[test]
fn cookie_jar_contains_primary_account_null_identity_manager() {
    assert!(!cookie_jar_contains_primary_account::<FakeIdentityManager>(
        None
    ));
}

#[test]
fn is_signed_in_to_browser_with_valid_credentials_null_identity_manager() {
    assert!(!is_signed_in_to_browser_with_valid_credentials::<
        FakeIdentityManager,
    >(None));
}

#[test]
fn is_signed_in_to_browser_with_valid_credentials_no_primary_account() {
    let im = FakeIdentityManager::default();
    assert!(!is_signed_in_to_browser_with_valid_credentials(Some(&im)));
}

#[test]
fn is_signed_in_to_browser_with_valid_credentials_valid_primary_account() {
    let mut im = FakeIdentityManager::default();
    im.make_primary_account_available("primary@example.com");
    assert!(is_signed_in_to_browser_with_valid_credentials(Some(&im)));
}

#[test]
fn is_signed_in_to_browser_with_valid_credentials_persistent_auth_error() {
    let mut im = FakeIdentityManager::default();
    let account = im.make_primary_account_available("primary@example.com");
    im.set_persistent_error(&account.account_id);
    assert!(!is_signed_in_to_browser_with_valid_credentials(Some(&im)));
}

#[test]
fn is_signed_in_to_browser_and_web_null_identity_manager() {
    assert!(!is_signed_in_to_browser_and_web::<FakeIdentityManager>(
        None
    ));
}

#[test]
fn is_signed_in_to_browser_and_web_not_signed_in_to_browser() {
    // Web-only sign-in: the account is in the cookie jar but is not the primary
    // account of the browser.
    let mut im = FakeIdentityManager::default();
    let email = "user@example.com";
    im.set_cookie_accounts(&[(email, test_gaia_id_for_email(email), false)]);
    assert!(!is_signed_in_to_browser_and_web(Some(&im)));
}

#[test]
fn is_signed_in_to_browser_and_web_not_in_cookie_jar() {
    let mut im = FakeIdentityManager::default();
    im.make_primary_account_available("primary@example.com");
    im.set_cookie_accounts(&[("other@example.com", gaia("other_gaia"), false)]);
    assert!(!is_signed_in_to_browser_and_web(Some(&im)));
}

#[test]
fn is_signed_in_to_browser_and_web_signed_in_to_browser_and_web() {
    let mut im = FakeIdentityManager::default();
    let primary_account = im.make_primary_account_available("primary@example.com");
    im.set_cookie_accounts(&[
        ("other@example.com", gaia("other_gaia"), false),
        (
            primary_account.email.as_str(),
            primary_account.gaia.clone(),
            false,
        ),
    ]);
    assert!(is_signed_in_to_browser_and_web(Some(&im)));
}

#[test]
fn is_signed_in_to_browser_and_web_signed_out_on_web() {
    // After a web sign-out, Gaia keeps the account in the cookie jar but marks
    // it as signed out.
    let mut im = FakeIdentityManager::default();
    let primary_account = im.make_primary_account_available("primary@example.com");
    im.set_cookie_accounts(&[(
        primary_account.email.as_str(),
        primary_account.gaia.clone(),
        true,
    )]);
    assert!(!is_signed_in_to_browser_and_web(Some(&im)));
}

#[test]
fn is_signed_in_to_browser_and_web_persistent_auth_error() {
    let mut im = FakeIdentityManager::default();
    let primary_account = im.make_primary_account_available("primary@example.com");
    im.set_cookie_accounts(&[(
        primary_account.email.as_str(),
        primary_account.gaia.clone(),
        false,
    )]);
    im.set_persistent_error(&primary_account.account_id);
    assert!(!is_signed_in_to_browser_and_web(Some(&im)));
}

#[test]
fn get_user_index_uses_the_leftmost_path_match() {
    // `RE2::PartialMatch` finds the first place where `/u/<digits>/` matches,
    // even after a `/u/` that is not followed by digits.
    assert_eq!(
        get_user_index(&gurl("https://google.com/u/abc/u/2/x")),
        Some(2)
    );
    assert_eq!(
        get_user_index(&gurl("https://google.com/u/0/u/2/x")),
        Some(0)
    );
    assert_eq!(get_user_index(&gurl("https://google.com/u/x/")), None);
    // A number that does not fit in an `int` makes the match fail, and the
    // query is used instead.
    assert_eq!(
        get_user_index(&gurl("https://google.com/u/99999999999/?authuser=3")),
        Some(3)
    );
}
