// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/core/browser/account_list_utils_unittest.cc`, for
//! Linux. The fixture is the identity manager fake of [`crate::testing`], the
//! account preview fake and a pref service. The tests that are built only for
//! iOS or Android are not ported; see `lib.rs`.

use std::rc::Rc;

use chromium_base::value::Value;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::signin_pref_names::GOOGLE_SERVICES_USERNAME_PATTERN;
use components_signin_s5::account_info::AccountInfo;
use components_signin_s6::identity_manager::IdentityManager;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::account_list_utils::{
    get_ordered_accounts_for_display, get_ordered_accounts_for_display_with_preview,
    get_single_account_for_promos,
};
use crate::testing::env::Env;
use crate::testing::fake::{FakeServices, TestCapabilities};
use crate::testing::prefs::{make_service, register};
use crate::testing::preview::TestAccountPreviewDataService;
use crate::testing::regex::TestRegexCompiler;

type Info = AccountInfo<TestCapabilities>;

const K_EMAIL1: &str = "acc1@gmail.com";
const K_EMAIL2: &str = "acc2@gmail.com";
const K_EMAIL3: &str = "acc3@gmail.com";
const K_EMAIL4: &str = "acc4@gmail.com";

/// The fixture of `AccountPreviewOrderedAccountsTest`.
struct Fixture {
    env: Env,
    local_state: Rc<PrefService>,
    preview: TestAccountPreviewDataService,
}

impl Fixture {
    fn new() -> Fixture {
        let local_state = make_service(|registry| {
            register(
                registry,
                GOOGLE_SERVICES_USERNAME_PATTERN,
                Value::String(String::new()),
            );
        })
        .0;
        Fixture {
            env: Env::new(),
            local_state,
            preview: TestAccountPreviewDataService::default(),
        }
    }

    fn im(&self) -> &IdentityManager<FakeServices> {
        self.env.im()
    }

    /// The local state, as the functions take it.
    fn state(&self) -> Option<&PrefService> {
        Some(self.local_state.as_ref())
    }

    fn set_pattern(&self, pattern: &str) {
        self.local_state
            .set_string(GOOGLE_SERVICES_USERNAME_PATTERN, pattern);
    }

    /// `MakeAccountsAvailableInOrder`: the accounts get refresh tokens, and the
    /// cookie jar lists them in the order of `emails`.
    fn make_accounts_available_in_order(&self, emails: &[&str]) -> Vec<Info> {
        let mut accounts = Vec::new();
        let mut cookie_params = Vec::new();
        for email in emails {
            let info = self.env.make_account_available(email);
            cookie_params.push((info.get_email().to_owned(), info.get_gaia_id().clone()));
            accounts.push(info);
        }
        self.env.set_cookie_accounts(&cookie_params);
        accounts
    }

    /// The 3-argument `GetOrderedAccountsForDisplay` with the fake preview
    /// service.
    fn ordered_with_preview(&self, state: Option<&PrefService>) -> Vec<Info> {
        get_ordered_accounts_for_display_with_preview(
            self.im(),
            Some(&self.preview),
            &TestRegexCompiler,
            state,
        )
    }

    /// The 3-argument `GetOrderedAccountsForDisplay` with no preview service.
    fn ordered_without_preview(&self, state: Option<&PrefService>) -> Vec<Info> {
        get_ordered_accounts_for_display_with_preview::<_, _, TestAccountPreviewDataService>(
            self.im(),
            None,
            &TestRegexCompiler,
            state,
        )
    }

    /// The 2-argument `GetOrderedAccountsForDisplay(identity_manager, local_state)`.
    fn ordered(&self, state: Option<&PrefService>) -> Vec<Info> {
        get_ordered_accounts_for_display(Some(self.im()), &TestRegexCompiler, state)
    }

    /// `GetSingleAccountForPromos` with the fake preview service.
    fn single_with_preview(&self, state: Option<&PrefService>) -> Info {
        get_single_account_for_promos(
            Some(self.im()),
            Some(&self.preview),
            &TestRegexCompiler,
            state,
        )
    }

    /// `GetSingleAccountForPromos` with no preview service.
    fn single_without_preview(&self, state: Option<&PrefService>) -> Info {
        get_single_account_for_promos::<_, _, TestAccountPreviewDataService>(
            Some(self.im()),
            None,
            &TestRegexCompiler,
            state,
        )
    }
}

fn gaia(info: &Info) -> GaiaId {
    info.get_gaia_id().clone()
}

fn gaias(accounts: &[Info]) -> Vec<GaiaId> {
    accounts.iter().map(gaia).collect()
}

// Port of `AccountPreviewOrderedAccountsTest.EmptyAccounts`.
#[test]
fn empty_accounts() {
    let f = Fixture::new();
    assert!(f.ordered_with_preview(f.state()).is_empty());
}

// Port of `AccountPreviewOrderedAccountsTest.NullPreviewServicePreservesDefaultOrder`.
#[test]
fn null_preview_service_preserves_default_order() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2]);
    assert_eq!(seeded.len(), 2);
    assert_eq!(
        gaias(&f.ordered_without_preview(f.state())),
        vec![gaia(&seeded[0]), gaia(&seeded[1])]
    );
}

// Port of `AccountPreviewOrderedAccountsTest.UnsetPreferencePreservesDefaultOrder`.
#[test]
fn unset_preference_preserves_default_order() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2]);
    assert_eq!(seeded.len(), 2);
    assert_eq!(
        gaias(&f.ordered_with_preview(f.state())),
        vec![gaia(&seeded[0]), gaia(&seeded[1])]
    );
}

// Port of `AccountPreviewOrderedAccountsTest.PromotesPreferredAccountToFrontWhenSignedOut`.
#[test]
fn promotes_preferred_account_to_front_when_signed_out() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2, K_EMAIL3]);
    assert_eq!(seeded.len(), 3);
    f.preview.set_preferred_account_for_signin(gaia(&seeded[2]));
    assert_eq!(
        gaias(&f.ordered_with_preview(f.state())),
        vec![gaia(&seeded[2]), gaia(&seeded[0]), gaia(&seeded[1])]
    );
}

// Port of `AccountPreviewOrderedAccountsTest.PreferredAccountAlreadyFirstPreservesOrder`.
#[test]
fn preferred_account_already_first_preserves_order() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2, K_EMAIL3]);
    assert_eq!(seeded.len(), 3);
    f.preview.set_preferred_account_for_signin(gaia(&seeded[0]));
    assert_eq!(
        gaias(&f.ordered_with_preview(f.state())),
        vec![gaia(&seeded[0]), gaia(&seeded[1]), gaia(&seeded[2])]
    );
}

// Port of `AccountPreviewOrderedAccountsTest.IgnoresUnknownPreferredAccount`.
#[test]
fn ignores_unknown_preferred_account() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2]);
    assert_eq!(seeded.len(), 2);
    f.preview
        .set_preferred_account_for_signin(GaiaId::new("unknown_gaia_id".to_owned()));
    assert_eq!(
        gaias(&f.ordered_with_preview(f.state())),
        vec![gaia(&seeded[0]), gaia(&seeded[1])]
    );
}

// Port of
// `AccountPreviewOrderedAccountsTest.FiltersDisallowedPreferredAccountWhenLocalStateProvided`.
#[test]
fn filters_disallowed_preferred_account_when_local_state_provided() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2]);
    assert_eq!(seeded.len(), 2);
    f.set_pattern("acc1@.*");
    f.preview.set_preferred_account_for_signin(gaia(&seeded[1]));
    assert_eq!(
        gaias(&f.ordered_with_preview(f.state())),
        vec![gaia(&seeded[0])]
    );
}

// Port of
// `AccountPreviewOrderedAccountsTest.FiltersDisallowedPrimaryAccountWhenLocalStateProvided`.
#[test]
fn filters_disallowed_primary_account_when_local_state_provided() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2]);
    assert_eq!(seeded.len(), 2);
    f.env.set_primary_account(K_EMAIL2, ConsentLevel::Signin);
    assert_eq!(
        gaias(&f.ordered(f.state())),
        vec![gaia(&seeded[1]), gaia(&seeded[0])]
    );
    f.set_pattern("acc1@.*");
    assert_eq!(gaias(&f.ordered(f.state())), vec![gaia(&seeded[0])]);
}

// Port of
// `AccountPreviewOrderedAccountsTest.NullLocalStateSkipsUsernamePatternFiltering`.
#[test]
fn null_local_state_skips_username_pattern_filtering() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2]);
    assert_eq!(seeded.len(), 2);
    f.set_pattern("acc1@.*");
    f.preview.set_preferred_account_for_signin(gaia(&seeded[1]));
    assert_eq!(
        gaias(&get_ordered_accounts_for_display_with_preview(
            f.im(),
            Some(&f.preview),
            &TestRegexCompiler,
            None,
        )),
        vec![gaia(&seeded[1]), gaia(&seeded[0])]
    );
}

// Port of
// `AccountPreviewOrderedAccountsTest.PlacesPrimaryAccountFirstIgnoringPreferredAccount`.
#[test]
fn places_primary_account_first_ignoring_preferred_account() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2, K_EMAIL3, K_EMAIL4]);
    assert_eq!(seeded.len(), 4);
    f.env.set_primary_account(K_EMAIL3, ConsentLevel::Signin);
    f.preview.set_preferred_account_for_signin(gaia(&seeded[3]));
    assert_eq!(
        gaias(&f.ordered_with_preview(f.state())),
        vec![
            gaia(&seeded[2]),
            gaia(&seeded[0]),
            gaia(&seeded[1]),
            gaia(&seeded[3])
        ]
    );
}

// Port of
// `AccountPreviewOrderedAccountsTest.OrdersCookieAccountsIndependentlyOfRefreshTokenOrder`.
#[test]
fn orders_cookie_accounts_independently_of_refresh_token_order() {
    let f = Fixture::new();
    let account1 = f.env.make_account_available(K_EMAIL1);
    let account2 = f.env.make_account_available(K_EMAIL2);
    let account3 = f.env.make_account_available(K_EMAIL3);
    let account4 = f.env.make_account_available(K_EMAIL4);
    let cookie = |info: &Info| (info.get_email().to_owned(), gaia(info));
    f.env.set_cookie_accounts(&[
        cookie(&account4),
        cookie(&account3),
        cookie(&account2),
        cookie(&account1),
    ]);
    assert_eq!(
        gaias(&f.ordered_with_preview(None)),
        vec![
            gaia(&account4),
            gaia(&account3),
            gaia(&account2),
            gaia(&account1)
        ]
    );
}

// Port of
// `AccountPreviewOrderedAccountsTest.IncludesPrimaryAccountMissingFromCookiesAndExcludesNonCookieAccounts`.
#[test]
fn includes_primary_account_missing_from_cookies_and_excludes_non_cookie_accounts() {
    let f = Fixture::new();
    let account1 = f.env.make_account_available(K_EMAIL1);
    let account2 = f.env.make_account_available(K_EMAIL2);
    let account3 = f.env.make_account_available(K_EMAIL3);
    let account4 = f.env.make_account_available(K_EMAIL4);
    f.env.set_primary_account(K_EMAIL1, ConsentLevel::Signin);
    let cookie = |info: &Info| (info.get_email().to_owned(), gaia(info));
    f.env
        .set_cookie_accounts(&[cookie(&account4), cookie(&account2)]);
    f.preview.set_preferred_account_for_signin(gaia(&account3));
    assert_eq!(
        gaias(&f.ordered_with_preview(None)),
        vec![gaia(&account1), gaia(&account4), gaia(&account2)]
    );
}

// Port of `AccountPreviewOrderedAccountsTest.SwitchingPrimaryAccountMovesNewPrimaryAccountFirst`.
#[test]
fn switching_primary_account_moves_new_primary_account_first() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL4, K_EMAIL3, K_EMAIL2, K_EMAIL1]);
    assert_eq!(seeded.len(), 4);
    f.env.set_primary_account(K_EMAIL3, ConsentLevel::Signin);
    assert!(f.env.remove_primary_account_but_keep_tokens());
    f.env.set_primary_account(K_EMAIL1, ConsentLevel::Signin);
    assert_eq!(
        gaias(&f.ordered_with_preview(None)),
        vec![
            gaia(&seeded[3]),
            gaia(&seeded[0]),
            gaia(&seeded[1]),
            gaia(&seeded[2])
        ]
    );
}

// Port of `AccountPreviewOrderedAccountsTest.GetOrderedAccountsForDisplayNoAccounts`.
#[test]
fn get_ordered_accounts_for_display_no_accounts() {
    let f = Fixture::new();
    assert!(f.ordered(None).is_empty());
}

// Port of `AccountPreviewOrderedAccountsTest.GetOrderedAccountsForDisplayPrimaryAccount`.
#[test]
fn get_ordered_accounts_for_display_primary_account() {
    let f = Fixture::new();
    let primary_account = f
        .env
        .make_primary_account_available(K_EMAIL1, ConsentLevel::Signin);
    let accounts = f.ordered(None);
    assert_eq!(accounts.len(), 1);
    assert_eq!(
        accounts[0].get_account_id(),
        primary_account.get_account_id()
    );
}

// Port of `AccountPreviewOrderedAccountsTest.GetOrderedAccountsForDisplayCookieOrderOnDesktop`.
#[test]
fn get_ordered_accounts_for_display_cookie_order_on_desktop() {
    let f = Fixture::new();
    let account1 = f.env.make_account_available("alpha@example.com");
    let account2 = f.env.make_account_available("beta@example.com");
    let cookie = |info: &Info| (info.get_email().to_owned(), gaia(info));
    f.env
        .set_cookie_accounts(&[cookie(&account2), cookie(&account1)]);
    let accounts = f.ordered(None);
    assert_eq!(accounts.len(), 2);
    assert_eq!(accounts[0].get_account_id(), account2.get_account_id());
    assert_eq!(accounts[1].get_account_id(), account1.get_account_id());

    f.set_pattern("alpha@.*");
    let filtered = f.ordered(f.state());
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].get_account_id(), account1.get_account_id());
}

// Port of
// `AccountPreviewOrderedAccountsTest.GetSingleAccountForPromosEmptyWhenNoAccounts`.
#[test]
fn get_single_account_for_promos_empty_when_no_accounts() {
    let f = Fixture::new();
    assert!(f.single_with_preview(f.state()).is_empty());
}

// Port of
// `AccountPreviewOrderedAccountsTest.GetSingleAccountForPromosNoPreferredAccountReturnsDefault`.
#[test]
fn get_single_account_for_promos_no_preferred_account_returns_default() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2]);
    assert_eq!(seeded.len(), 2);
    assert_eq!(gaia(&f.single_with_preview(f.state())), gaia(&seeded[0]));
    assert_eq!(gaia(&f.single_without_preview(f.state())), gaia(&seeded[0]));
}

// Port of
// `AccountPreviewOrderedAccountsTest.GetSingleAccountForPromosPreferredAccountUsedWhenAvailable`.
#[test]
fn get_single_account_for_promos_preferred_account_used_when_available() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2]);
    assert_eq!(seeded.len(), 2);
    f.preview.set_preferred_account_for_signin(gaia(&seeded[1]));
    assert_eq!(gaia(&f.single_with_preview(f.state())), gaia(&seeded[1]));
    assert_eq!(gaia(&f.single_without_preview(f.state())), gaia(&seeded[0]));
}

// Port of
// `AccountPreviewOrderedAccountsTest.GetSingleAccountForPromosPreferredAccountInvalidFallsBackToDefault`.
#[test]
fn get_single_account_for_promos_preferred_account_invalid_falls_back_to_default() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1]);
    assert_eq!(seeded.len(), 1);
    f.preview
        .set_preferred_account_for_signin(GaiaId::new("unknown_gaia_id".to_owned()));
    assert_eq!(gaia(&f.single_with_preview(f.state())), gaia(&seeded[0]));
}

// Port of
// `AccountPreviewOrderedAccountsTest.GetSingleAccountForPromosFiltersDisallowedPreferredAccount`.
#[test]
fn get_single_account_for_promos_filters_disallowed_preferred_account() {
    let f = Fixture::new();
    let seeded = f.make_accounts_available_in_order(&[K_EMAIL1, K_EMAIL2]);
    assert_eq!(seeded.len(), 2);
    f.set_pattern("acc1@.*");
    f.preview.set_preferred_account_for_signin(gaia(&seeded[1]));
    assert_eq!(gaia(&f.single_with_preview(f.state())), gaia(&seeded[0]));
}
