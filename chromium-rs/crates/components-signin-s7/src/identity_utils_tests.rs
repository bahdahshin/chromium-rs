// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/identity_utils_unittest.cc`,
//! for Linux. The tests use the regex engine and the identity manager fakes of
//! [`crate::testing`], and a real pref service.

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::testing::prefs::{make_service, register};
use chromium_base::value::Value;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::signin_pref_names::GOOGLE_SERVICES_USERNAME_PATTERN;
use components_signin_s6::identity_manager::IdentityManager;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_auth_util::ListedAccount;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::identity_utils::{
    get_all_gaia_ids_for_keyed_preferences, get_primary_account_eligibility, get_signed_in_state,
    is_primary_account_eligibility_restricted_by_policy, is_username_allowed_by_pattern_from_prefs,
    is_username_pattern_valid, PrimaryAccountEligibility, SignedInState,
};
use crate::testing::env::Env;
use crate::testing::fake::FakeServices;
use crate::testing::regex::TestRegexCompiler;

const K_USERNAME: &str = "test@test.com";

const K_VALID_WILDCARD_PATTERN: &str = ".*@test.com";
const K_INVALID_WILDCARD_PATTERN: &str = "*@test.com";

const K_MATCHING_PATTERN1: &str = "test@test.com";
const K_MATCHING_PATTERN2: &str = ".*@test.com";
const K_MATCHING_PATTERN3: &str = "test@.*.com";
const K_MATCHING_PATTERN4: &str = ".*@.*.com";
const K_MATCHING_PATTERN5: &str = ".*@.*";
const K_MATCHING_PATTERN6: &str = ".*";

const K_NON_MATCHING_PATTERN: &str = ".*foo.*";
const K_NON_MATCHING_USERNAME_PATTERN: &str = "foo@test.com";
const K_NON_MATCHING_DOMAIN_PATTERN: &str = "test@foo.com";

/// A pref service with the username pattern registered, as the fixture of
/// `IdentityUtilsIsUsernameAllowedTest` and of the eligibility tests does.
fn prefs_with_username_pattern() -> Rc<PrefService> {
    make_service(|registry| {
        register(
            registry,
            GOOGLE_SERVICES_USERNAME_PATTERN,
            Value::String(String::new()),
        );
    })
    .0
}

fn set_pattern(prefs: &PrefService, pattern: &str) {
    prefs.set_string(GOOGLE_SERVICES_USERNAME_PATTERN, pattern);
}

fn cookie_account(gaia_id: &str) -> ListedAccount {
    ListedAccount {
        gaia_id: GaiaId::new(gaia_id.to_owned()),
        ..ListedAccount::default()
    }
}

fn gaia_ids(values: &[&str]) -> BTreeSet<GaiaId> {
    values
        .iter()
        .map(|value| GaiaId::new((*value).to_owned()))
        .collect()
}

// Port of `IdentityUtilsIsUsernameAllowedTest.EmptyPatterns`.
#[test]
fn empty_patterns() {
    let prefs = prefs_with_username_pattern();
    set_pattern(&prefs, "");
    assert!(is_username_allowed_by_pattern_from_prefs(
        &TestRegexCompiler,
        Some(prefs.as_ref()),
        K_USERNAME
    ));

    set_pattern(&prefs, "   ");
    assert!(!is_username_allowed_by_pattern_from_prefs(
        &TestRegexCompiler,
        Some(prefs.as_ref()),
        K_USERNAME
    ));
}

// Port of `IdentityUtilsIsUsernameAllowedTest.InvalidWildcardPatterns`.
#[test]
fn invalid_wildcard_patterns() {
    // A pattern like "*@foo.com" gets a "." in front before it is compiled.
    let prefs = prefs_with_username_pattern();
    set_pattern(&prefs, K_VALID_WILDCARD_PATTERN);
    assert!(is_username_allowed_by_pattern_from_prefs(
        &TestRegexCompiler,
        Some(prefs.as_ref()),
        K_USERNAME
    ));

    set_pattern(&prefs, K_INVALID_WILDCARD_PATTERN);
    assert!(is_username_allowed_by_pattern_from_prefs(
        &TestRegexCompiler,
        Some(prefs.as_ref()),
        K_USERNAME
    ));
}

// Port of `IdentityUtilsIsUsernameAllowedTest.MatchingWildcardPatterns`.
#[test]
fn matching_wildcard_patterns() {
    let prefs = prefs_with_username_pattern();
    let allowed = |pattern: &str| {
        set_pattern(&prefs, pattern);
        is_username_allowed_by_pattern_from_prefs(
            &TestRegexCompiler,
            Some(prefs.as_ref()),
            K_USERNAME,
        )
    };

    assert!(allowed(K_MATCHING_PATTERN1));
    assert!(allowed(K_MATCHING_PATTERN2));
    assert!(allowed(K_MATCHING_PATTERN3));
    assert!(allowed(K_MATCHING_PATTERN4));
    assert!(allowed(K_MATCHING_PATTERN5));
    assert!(allowed(K_MATCHING_PATTERN6));

    assert!(!allowed(K_NON_MATCHING_PATTERN));
    assert!(!allowed(K_NON_MATCHING_USERNAME_PATTERN));
    assert!(!allowed(K_NON_MATCHING_DOMAIN_PATTERN));
}

// Port of `IdentityUtilsIsUsernameAllowedTest.ValidUsernamePatterns`.
#[test]
fn valid_username_patterns() {
    let valid_patterns = [
        "",
        ".*",
        ".+",
        ".*@.*",
        "*@example.com",
        "*@corp.com",
        ".*@example\\.com",
        "^.*@(corp|sub)\\.example\\.com$",
        "alice@corp\\.com|bob@corp\\.com",
        ".*@google.com",
        ".*@acme\\.[a-z]{2,}",
        ".*@acme\\..*",
        ".*@acme\\.(?:com|org)",
    ];
    for pattern in valid_patterns {
        assert!(
            is_username_pattern_valid(&TestRegexCompiler, pattern),
            "pattern {pattern:?} must be valid"
        );
    }
}

// Port of `IdentityUtilsIsUsernameAllowedTest.InvalidUsernamePatterns`.
#[test]
fn invalid_username_patterns() {
    let invalid_patterns = [
        "0",
        "false",
        "   ",
        "[",
        "Login@NotAllowed",
        ".*@NotAllowed",
        "@domain.com",
        "^@domain.com",
        ".*@acme\\.",
    ];
    for pattern in invalid_patterns {
        assert!(
            !is_username_pattern_valid(&TestRegexCompiler, pattern),
            "pattern {pattern:?} must be invalid"
        );
    }
}

// Port of `IdentityUtilsTest.GetAllGaiaIdsForKeyedPreferences`.
#[test]
fn keyed_prefs_gaia_ids() {
    let mut cookie_accounts: Vec<ListedAccount> =
        (0..3).map(|i| cookie_account(&i.to_string())).collect();
    // One account is signed out and one is invalid, so that all accounts are
    // handled whatever their status.
    cookie_accounts[1].signed_out = true;
    cookie_accounts[2].valid = false;

    let env = Env::new();

    // No accounts in cookie, no identity manager.
    assert_eq!(
        get_all_gaia_ids_for_keyed_preferences(
            None::<&IdentityManager<FakeServices>>,
            &AccountsInCookieJarInfo::new(true, &[])
        ),
        gaia_ids(&[])
    );

    // No accounts in cookie, empty identity manager.
    assert_eq!(
        get_all_gaia_ids_for_keyed_preferences(
            Some(env.im()),
            &AccountsInCookieJarInfo::new(true, &[])
        ),
        gaia_ids(&[])
    );

    // Signed in cookie, empty identity manager.
    assert_eq!(
        get_all_gaia_ids_for_keyed_preferences(
            Some(env.im()),
            &AccountsInCookieJarInfo::new(true, &[cookie_accounts[0].clone()])
        ),
        gaia_ids(&["0"])
    );

    // Signed out cookie, empty identity manager.
    assert_eq!(
        get_all_gaia_ids_for_keyed_preferences(
            Some(env.im()),
            &AccountsInCookieJarInfo::new(true, &[cookie_accounts[1].clone()])
        ),
        gaia_ids(&["1"])
    );

    // Signed in, signed out and invalid accounts in cookies, empty identity
    // manager.
    assert_eq!(
        get_all_gaia_ids_for_keyed_preferences(
            Some(env.im()),
            &AccountsInCookieJarInfo::new(true, &cookie_accounts)
        ),
        gaia_ids(&["0", "1", "2"])
    );

    let account_info = env.make_primary_account_available("test@gmail.com", ConsentLevel::Signin);
    let primary_gaia = account_info.get_gaia_id().clone();

    // No accounts in cookie, primary account in identity manager.
    assert_eq!(
        get_all_gaia_ids_for_keyed_preferences(
            Some(env.im()),
            &AccountsInCookieJarInfo::new(true, &[])
        ),
        BTreeSet::from([primary_gaia.clone()])
    );

    // Primary account is valid in cookies.
    let cookie_for_primary = ListedAccount {
        gaia_id: primary_gaia.clone(),
        ..ListedAccount::default()
    };
    assert_eq!(
        get_all_gaia_ids_for_keyed_preferences(
            Some(env.im()),
            &AccountsInCookieJarInfo::new(
                true,
                &[
                    cookie_for_primary,
                    cookie_accounts[0].clone(),
                    cookie_accounts[1].clone()
                ]
            )
        ),
        BTreeSet::from([
            primary_gaia.clone(),
            GaiaId::new("0".to_owned()),
            GaiaId::new("1".to_owned())
        ])
    );

    // Primary account is invalid in cookies.
    let cookie_invalid_primary = ListedAccount {
        gaia_id: primary_gaia.clone(),
        valid: false,
        ..ListedAccount::default()
    };
    assert_eq!(
        get_all_gaia_ids_for_keyed_preferences(
            Some(env.im()),
            &AccountsInCookieJarInfo::new(
                true,
                &[
                    cookie_accounts[0].clone(),
                    cookie_accounts[1].clone(),
                    cookie_invalid_primary
                ]
            )
        ),
        BTreeSet::from([
            primary_gaia.clone(),
            GaiaId::new("0".to_owned()),
            GaiaId::new("1".to_owned())
        ])
    );

    // Primary account is signed out in cookies.
    let cookie_signed_out_primary = ListedAccount {
        gaia_id: primary_gaia.clone(),
        signed_out: true,
        ..ListedAccount::default()
    };
    assert_eq!(
        get_all_gaia_ids_for_keyed_preferences(
            Some(env.im()),
            &AccountsInCookieJarInfo::new(
                true,
                &[
                    cookie_accounts[0].clone(),
                    cookie_accounts[1].clone(),
                    cookie_signed_out_primary
                ]
            )
        ),
        BTreeSet::from([
            primary_gaia,
            GaiaId::new("0".to_owned()),
            GaiaId::new("1".to_owned())
        ])
    );
}

// Port of
// `IdentityUtilsTest.GetAllGaiaIdsForKeyedPreferencesWithSecondaryAccountWithRefreshToken`.
#[test]
fn keyed_prefs_with_secondary_account_with_refresh_token() {
    let env = Env::new();
    let primary_account =
        env.make_primary_account_available("test@gmail.com", ConsentLevel::Signin);
    let secondary_account = env.make_account_available("secondary@gmail.com");

    let cookie_account = cookie_account("cookie_gaia_id");
    let result = get_all_gaia_ids_for_keyed_preferences(
        Some(env.im()),
        &AccountsInCookieJarInfo::new(true, &[cookie_account]),
    );

    // Accounts with refresh tokens are kept even if they are not in the cookie
    // jar.
    assert_eq!(
        result,
        BTreeSet::from([
            primary_account.get_gaia_id().clone(),
            secondary_account.get_gaia_id().clone(),
            GaiaId::new("cookie_gaia_id".to_owned()),
        ])
    );
}

// Port of `IdentityUtilsTest.GetAllGaiaIdsForKeyedPreferencesWhenSignedOutWithRefreshToken`.
#[test]
fn keyed_prefs_when_signed_out_with_refresh_token() {
    let env = Env::new();
    let account = env.make_account_available("account@gmail.com");
    assert!(!env.im().has_primary_account(ConsentLevel::Signin));

    assert_eq!(
        get_all_gaia_ids_for_keyed_preferences(
            Some(env.im()),
            &AccountsInCookieJarInfo::new(true, &[])
        ),
        BTreeSet::from([account.get_gaia_id().clone()])
    );

    let account_id: CoreAccountId = account.get_account_id().clone();
    env.remove_refresh_token_for_account(&account_id);
    assert_eq!(
        get_all_gaia_ids_for_keyed_preferences(
            Some(env.im()),
            &AccountsInCookieJarInfo::new(true, &[])
        ),
        BTreeSet::new()
    );
}

// Port of `IdentityUtilsTest.GetSignedInStateSigninAndWebStates`.
#[test]
fn get_signed_in_state_signin_and_web_states() {
    let env = Env::new();
    assert_eq!(
        get_signed_in_state::<FakeServices>(None),
        SignedInState::SignedOut
    );
    assert_eq!(
        get_signed_in_state(Some(env.im())),
        SignedInState::SignedOut
    );

    // A secondary account with a refresh token and no primary account is
    // web-only signed in.
    env.make_account_available("test@example.com");
    assert_eq!(
        get_signed_in_state(Some(env.im())),
        SignedInState::WebOnlySignedIn
    );

    // Promoting it to `ConsentLevel::Signin` makes it signed in, and a
    // persistent refresh-token error makes it sign-in pending.
    env.set_primary_account("test@example.com", ConsentLevel::Signin);
    assert_eq!(get_signed_in_state(Some(env.im())), SignedInState::SignedIn);

    env.set_invalid_refresh_token_for_primary_account();
    assert_eq!(
        get_signed_in_state(Some(env.im())),
        SignedInState::SignInPending
    );

    env.set_refresh_token_for_primary_account();
    assert_eq!(get_signed_in_state(Some(env.im())), SignedInState::SignedIn);

    env.clear_primary_account();
    assert_eq!(
        get_signed_in_state(Some(env.im())),
        SignedInState::SignedOut
    );
}

// Port of `IdentityUtilsTest.GetSignedInStateSyncingAndPausedStates`.
#[test]
fn get_signed_in_state_syncing_and_paused_states() {
    let env = Env::new();
    env.make_primary_account_available("sync@example.com", ConsentLevel::Sync);
    assert_eq!(get_signed_in_state(Some(env.im())), SignedInState::Syncing);

    env.set_invalid_refresh_token_for_primary_account();
    assert_eq!(
        get_signed_in_state(Some(env.im())),
        SignedInState::SyncPaused
    );
}

// Port of `IdentityUtilsPrimaryAccountEligibilityTest.EmptyPattern`.
#[test]
fn primary_account_eligibility_empty_pattern() {
    let local_state = prefs_with_username_pattern();
    assert!(!is_primary_account_eligibility_restricted_by_policy(Some(
        local_state.as_ref()
    )));
    assert_eq!(
        get_primary_account_eligibility(
            &TestRegexCompiler,
            Some(local_state.as_ref()),
            "user@example.com"
        ),
        PrimaryAccountEligibility::Eligible
    );

    set_pattern(&local_state, "");
    assert!(!is_primary_account_eligibility_restricted_by_policy(Some(
        local_state.as_ref()
    )));
    assert_eq!(
        get_primary_account_eligibility(
            &TestRegexCompiler,
            Some(local_state.as_ref()),
            "user@example.com"
        ),
        PrimaryAccountEligibility::Eligible
    );
}

// Port of `IdentityUtilsPrimaryAccountEligibilityTest.MatchingAndNonMatchingEmails`.
#[test]
fn primary_account_eligibility_matching_and_non_matching_emails() {
    let local_state = prefs_with_username_pattern();
    set_pattern(&local_state, ".*@example\\.com");
    let state = Some(local_state.as_ref());

    assert!(is_primary_account_eligibility_restricted_by_policy(state));
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, "user@example.com"),
        PrimaryAccountEligibility::Eligible
    );
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, "user@other.com"),
        PrimaryAccountEligibility::NotAllowedByPolicy
    );
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, "user@example.com.other.com"),
        PrimaryAccountEligibility::NotAllowedByPolicy
    );
}

// Port of `IdentityUtilsPrimaryAccountEligibilityTest.CaseInsensitiveMatching`.
#[test]
fn primary_account_eligibility_case_insensitive_matching() {
    let local_state = prefs_with_username_pattern();
    set_pattern(&local_state, ".*@Example\\.com");
    let state = Some(local_state.as_ref());

    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, "user@example.com"),
        PrimaryAccountEligibility::Eligible
    );
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, "USER@EXAMPLE.COM"),
        PrimaryAccountEligibility::Eligible
    );
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, "User@Example.Com"),
        PrimaryAccountEligibility::Eligible
    );
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, "USER@OTHER.COM"),
        PrimaryAccountEligibility::NotAllowedByPolicy
    );
}

// Port of `IdentityUtilsPrimaryAccountEligibilityTest.PatternStartingWithAsterisk`.
#[test]
fn primary_account_eligibility_pattern_starting_with_asterisk() {
    let local_state = prefs_with_username_pattern();
    set_pattern(&local_state, "*@example.com");
    let state = Some(local_state.as_ref());

    assert!(is_primary_account_eligibility_restricted_by_policy(state));
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, "user@example.com"),
        PrimaryAccountEligibility::Eligible
    );
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, "user@other.com"),
        PrimaryAccountEligibility::NotAllowedByPolicy
    );
}

// Port of `IdentityUtilsPrimaryAccountEligibilityTest.InvalidPattern`.
#[test]
fn primary_account_eligibility_invalid_pattern() {
    let local_state = prefs_with_username_pattern();
    set_pattern(&local_state, "[");
    let state = Some(local_state.as_ref());

    assert!(is_primary_account_eligibility_restricted_by_policy(state));
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, "user@example.com"),
        PrimaryAccountEligibility::NotAllowedByPolicy
    );

    set_pattern(&local_state, "   ");
    let state = Some(local_state.as_ref());

    assert!(is_primary_account_eligibility_restricted_by_policy(state));
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, "user@example.com"),
        PrimaryAccountEligibility::NotAllowedByPolicy
    );
}

// Port of `IdentityUtilsPrimaryAccountEligibilityTest.EmptyEmail`.
#[test]
fn primary_account_eligibility_empty_email() {
    let local_state = prefs_with_username_pattern();
    let state = Some(local_state.as_ref());
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, state, ""),
        PrimaryAccountEligibility::Eligible
    );

    set_pattern(&local_state, ".*");
    assert_eq!(
        get_primary_account_eligibility(&TestRegexCompiler, Some(local_state.as_ref()), ""),
        PrimaryAccountEligibility::NotAllowedByPolicy
    );
}
