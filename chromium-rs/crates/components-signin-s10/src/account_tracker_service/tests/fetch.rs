// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `account_tracker_service_unittest.cc` that check the
//! tracker when the account fetcher reports its results.
//!
//! Here the fetcher's calls on the tracker are made by the fake functions
//! below, with the inputs of the C++ fake services: start and stop of the
//! tracking on the token events, the user info, the image and the
//! capabilities. The tests that run the real `AccountFetcherService` are in
//! `fetcher.rs`.

use std::collections::BTreeMap;

use components_signin_s1::account_capabilities_constants::IS_SUBJECT_TO_PARENTAL_CONTROLS_CAPABILITY_NAME;
use components_url_formatter_s2::account_capabilities::supported_account_capability_names;

use super::*;
use crate::account_info_util::account_info_from_user_info;

/// `AccountKeyToFullName`, `AccountKeyToGivenName` and `AccountKeyToLocale` are
/// the helpers of `tests.rs`.
const ALPHA: &str = "alpha";
const BETA: &str = "beta";
const CHILD: &str = "child";
const EDU: &str = "EDU";
const ADVANCED_PROTECTION: &str = "advanced_protection";

/// The user info that the Gaia servers return for `key`, as the parsed
/// response of `GenerateValidTokenInfoResponse`.
fn token_info_dict(key: &str, picture_url: &str) -> Dict {
    let fields = [
        ("id", key_gaia_id(key).as_str().to_owned()),
        ("email", key_email(key)),
        ("hd", String::new()),
        ("name", key_full_name(key)),
        ("given_name", key_given_name(key)),
        ("locale", key_locale(key)),
        ("picture", picture_url.to_owned()),
    ];
    let mut dict = Dict::new();
    for (name, value) in fields {
        dict.insert(name.to_owned(), Value::String(value));
    }
    dict
}

/// The image that `FakeImageDecoder` returns for any data: `CreateImage(2, 3)`.
fn decoded_image() -> Image {
    let bitmap = Bitmap::new(ImageInfo::n32_premul(2, 3)).expect("bitmap");
    Image::create_from_1x_bitmap(bitmap).expect("image")
}

/// `AccountCapabilitiesTestMutator::SetAllSupportedCapabilities`, with `value`
/// for every supported name.
fn all_capabilities(value: bool) -> AccountCapabilities {
    let map: BTreeMap<String, bool> = supported_account_capability_names()
        .into_iter()
        .map(|name| (name.to_owned(), value))
        .collect();
    AccountCapabilities::from(map)
}

/// The fake token service issues a refresh token for `key`, and the fetcher
/// starts tracking the account (`RefreshAccountInfo`).
fn simulate_token_available(f: &Fixture, key: &str) {
    let account_id = key_account_id(key);
    f.tokens.borrow_mut().insert(account_id.clone());
    f.tracker().start_tracking_account(&account_id);
}

/// The fake token service revokes the token, and the fetcher stops tracking the
/// account (`OnRefreshTokenRevoked`).
fn simulate_token_revoked(f: &Fixture, key: &str) {
    let account_id = key_account_id(key);
    f.tokens.borrow_mut().remove(&account_id);
    f.tracker().stop_tracking_account(&account_id);
}

/// The user info of `key` arrives with `picture_url`, and the fetcher hands it
/// to the tracker (`OnUserInfoFetchCompleted`).
fn return_user_info(f: &Fixture, key: &str, picture_url: &str) {
    let fetched = account_info_from_user_info(&token_info_dict(key, picture_url), &f.features)
        .expect("user info with a Gaia ID and an email");
    f.tracker()
        .set_account_info_from_user_info(&key_account_id(key), &fetched);
}

/// `ReturnAccountInfoFetchSuccess`.
fn return_account_info_fetch_success(f: &Fixture, key: &str) {
    return_user_info(f, key, &key_picture_url(key));
}

/// `ReturnAccountImageFetchSuccess`: the image is set with its URL and size
/// (`OnImageFetched`).
fn return_account_image_fetch_success(f: &Fixture, key: &str) {
    f.tracker().set_account_image(
        &key_account_id(key),
        &key_picture_url_with_size(key),
        &decoded_image(),
    );
}

/// `ReturnAccountImageFetchFailure`. The fetcher ignores an image that is not
/// HTTP OK, so nothing reaches the tracker.
fn return_account_image_fetch_failure(_f: &Fixture, _key: &str) {}

/// `ReturnAccountCapabilitiesFetchSuccess`: the capabilities of the alpha
/// account are all true, and the others are all false.
fn return_account_capabilities_fetch_success(f: &Fixture, key: &str) {
    f.tracker()
        .set_account_capabilities(&key_account_id(key), &all_capabilities(key == ALPHA));
}

/// `SimulateParentalSupervisionCheckComplete` on the non-ChromeOS side: only
/// the parental supervision capability is fetched.
fn simulate_parental_supervision_check_complete(f: &Fixture, key: &str, subject: bool) {
    let mut map = BTreeMap::new();
    map.insert(
        IS_SUBJECT_TO_PARENTAL_CONTROLS_CAPABILITY_NAME.to_owned(),
        subject,
    );
    f.tracker()
        .set_account_capabilities(&key_account_id(key), &AccountCapabilities::from(map));
}

/// `CheckAccountDetails`.
fn check_account_details(key: &str, info: &TrackedAccountInfo) {
    assert_eq!(info.get_account_id(), &key_account_id(key));
    assert_eq!(info.get_gaia_id(), &key_gaia_id(key));
    assert_eq!(info.get_email(), key_email(key));
    assert_eq!(info.get_hosted_domain(), Some(""));
    assert_eq!(info.get_full_name(), Some(key_full_name(key).as_str()));
    assert_eq!(info.get_given_name(), Some(key_given_name(key).as_str()));
    assert_eq!(info.get_locale(), Some(key_locale(key).as_str()));
}

/// `CheckAccountCapabilities`.
fn check_account_capabilities(key: &str, info: &TrackedAccountInfo) {
    assert_eq!(
        info.get_account_capabilities(),
        &all_capabilities(key == ALPHA)
    );
}

#[test]
fn get_accounts() {
    let mut f = Fixture::new(false);
    f.reset_tracker();
    simulate_token_available(&f, ALPHA);
    simulate_token_available(&f, BETA);
    simulate_token_available(&f, "gamma");
    return_account_info_fetch_success(&f, ALPHA);
    return_account_info_fetch_success(&f, BETA);
    return_account_info_fetch_success(&f, "gamma");

    let infos = f.tracker().get_accounts();
    assert_eq!(infos.len(), 3);
    check_account_details(ALPHA, &infos[0]);
    check_account_details(BETA, &infos[1]);
    check_account_details("gamma", &infos[2]);
}

#[test]
fn get_account_info_token_available() {
    let mut f = Fixture::new(false);
    f.enable_gaia_account_id_enforcement();
    f.reset_tracker();

    simulate_token_available(&f, ALPHA);
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert_eq!(info.get_account_id(), &key_account_id(ALPHA));
    assert_eq!(info.get_gaia_id(), &key_gaia_id(ALPHA));
    assert_eq!(info.get_email(), "");
}

#[test]
fn get_account_info_token_available_gaia_id_enforcement_disabled() {
    let mut f = Fixture::new(false);
    // The feature is on by default on Linux, so it is turned off here.
    f.features.set_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT, false);
    f.reset_tracker();

    simulate_token_available(&f, ALPHA);
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert_eq!(info.get_account_id(), &key_account_id(ALPHA));
    assert_eq!(info.get_gaia_id(), &GaiaId::default());
    assert_eq!(info.get_email(), "");
}

#[test]
fn get_account_info_token_available_user_info() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, ALPHA);
    return_account_info_fetch_success(&f, ALPHA);
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    check_account_details(ALPHA, &info);
}

#[test]
fn find_account_info_by_gaia_id() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, ALPHA);
    return_account_info_fetch_success(&f, ALPHA);

    let gaia_id_alpha = key_gaia_id(ALPHA);
    let info = f.tracker().find_account_info_by_gaia_id(&gaia_id_alpha);
    assert_eq!(info.get_account_id(), &key_account_id(ALPHA));
    assert_eq!(info.get_gaia_id(), &gaia_id_alpha);

    let info = f.tracker().find_account_info_by_gaia_id(&key_gaia_id(BETA));
    assert!(info.get_account_id().empty());
}

#[test]
fn find_account_info_by_email() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, ALPHA);
    return_account_info_fetch_success(&f, ALPHA);

    let email_alpha = key_email(ALPHA);
    let info = f.tracker().find_account_info_by_email(&email_alpha);
    assert_eq!(info.get_account_id(), &key_account_id(ALPHA));
    assert_eq!(info.get_email(), email_alpha);

    // Should also work with "canonically-equal" email addresses.
    let info = f.tracker().find_account_info_by_email("Alpha@Gmail.COM");
    assert_eq!(info.get_account_id(), &key_account_id(ALPHA));
    assert_eq!(info.get_email(), email_alpha);
    let info = f.tracker().find_account_info_by_email("al.pha@gmail.com");
    assert_eq!(info.get_account_id(), &key_account_id(ALPHA));
    assert_eq!(info.get_email(), email_alpha);

    let info = f.tracker().find_account_info_by_email(&key_email(BETA));
    assert_eq!(info.get_account_id(), &CoreAccountId::default());
}

#[test]
fn persistence() {
    let dir = TempDir::new("persistence");
    let mut f = Fixture::new(false);
    f.create_tracker(dir.path());

    // Create a tracker and add two accounts. This should cause the accounts to
    // be saved to persistence.
    simulate_token_available(&f, ALPHA);
    return_account_info_fetch_success(&f, ALPHA);
    return_account_image_fetch_success(&f, ALPHA);
    return_account_capabilities_fetch_success(&f, ALPHA);
    simulate_token_available(&f, BETA);
    return_account_info_fetch_success(&f, BETA);
    return_account_image_fetch_success(&f, BETA);
    return_account_capabilities_fetch_success(&f, BETA);

    // Create a new tracker and make sure it loads the accounts (including the
    // images) correctly from persistence.
    f.take_events();
    f.create_tracker(dir.path());

    let infos = f.tracker().get_accounts();
    assert_eq!(infos.len(), 2);
    check_account_details(ALPHA, &infos[0]);
    check_account_details(BETA, &infos[1]);
    check_account_capabilities(ALPHA, &infos[0]);
    check_account_capabilities(BETA, &infos[1]);

    // Wait until all account images are loaded.
    f.run_until_idle();
    assert_eq!(
        f.take_events(),
        vec![
            updated(
                &key_account_id(ALPHA),
                &key_gaia_id(ALPHA),
                &key_email(ALPHA)
            ),
            updated(&key_account_id(BETA), &key_gaia_id(BETA), &key_email(BETA)),
        ]
    );

    // Remove an account. This will allow testing removal as well as child
    // accounts, which are only allowed for a single account.
    simulate_token_revoked(&f, ALPHA);
    // Simulate an update to child account state based on capabilities change
    // to trigger `SetIsChildAccount`.
    f.tracker()
        .set_is_child_account(&key_account_id(BETA), true);
    f.tracker()
        .set_is_advanced_protection_account(&key_account_id(BETA), true);

    // Create a new tracker and make sure it loads the single account from
    // persistence. Also verify it is a child account.
    f.create_tracker(dir.path());

    let infos = f.tracker().get_accounts();
    assert_eq!(infos.len(), 1);
    check_account_details(BETA, &infos[0]);
    check_account_capabilities(BETA, &infos[0]);
    assert_eq!(infos[0].is_child_account(), Tribool::True);
    assert!(infos[0].is_under_advanced_protection());

    // Delete the account tracker before the user data directory is removed, so
    // that all in-use files are closed.
    f.reset_tracker();
}

#[test]
fn persistence_load_account_images_from_disk_fails() {
    let dir = TempDir::new("images-from-disk-fails");
    let mut f = Fixture::new(false);
    f.create_tracker(dir.path());

    // Create a tracker and save to prefs a valid account and an image.
    simulate_token_available(&f, ALPHA);
    return_account_info_fetch_success(&f, ALPHA);
    return_account_image_fetch_success(&f, ALPHA);

    let account_id = key_account_id(ALPHA);
    let info = f.tracker().get_account_info(&account_id);
    assert_eq!(info.get_account_id(), &account_id);
    assert!(info.get_avatar_image().is_some());
    assert!(info.get_last_downloaded_avatar_url_with_size().is_some());

    // Wait until the account image is saved.
    f.run_until_idle();

    // Delete an avatar image to simulate a read problem for the next tracker.
    let image_path = dir
        .path()
        .join("Accounts")
        .join("Avatar Images")
        .join(account_id.as_str());
    std::fs::remove_file(&image_path).expect("the avatar image was saved");

    // Create a new tracker and make sure it loads the accounts.
    f.create_tracker(dir.path());

    // Wait until the account image is loaded.
    f.run_until_idle();

    // Verify that the image is empty and the URL has been cleared.
    let info = f.tracker().get_account_info(&account_id);
    assert_eq!(info.get_account_id(), &account_id);
    assert!(info.get_avatar_image().is_none());
    assert!(info.get_last_downloaded_avatar_url_with_size().is_none());
    f.reset_tracker();
}

#[test]
fn token_available_user_info_revoked() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, ALPHA);
    return_account_info_fetch_success(&f, ALPHA);
    assert_eq!(
        f.take_events(),
        vec![updated(
            &key_account_id(ALPHA),
            &key_gaia_id(ALPHA),
            &key_email(ALPHA)
        )]
    );

    simulate_token_revoked(&f, ALPHA);
    assert_eq!(
        f.take_events(),
        vec![removed(
            &key_account_id(ALPHA),
            &key_gaia_id(ALPHA),
            &key_email(ALPHA)
        )]
    );
}

/// `TestAccountCapabilitiesSubjectToParentalSupervision`.
fn test_account_capabilities_subject_to_parental_supervision(
    capability_value: bool,
    expected_is_child_account: Tribool,
) {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, CHILD);
    let info = f.tracker().get_account_info(&key_account_id(CHILD));
    assert_eq!(info.is_child_account(), Tribool::Unknown);

    // AccountUpdated notification requires account's gaia to be known. Set
    // account's user info first to receive an UPDATED event when capabilities
    // are fetched.
    return_account_info_fetch_success(&f, CHILD);
    f.take_events();

    simulate_parental_supervision_check_complete(&f, CHILD, capability_value);

    let info = f.tracker().get_account_info(&key_account_id(CHILD));
    assert_eq!(info.is_child_account(), expected_is_child_account);
}

#[test]
fn token_available_account_capabilities_subject_to_parental_supervision() {
    test_account_capabilities_subject_to_parental_supervision(true, Tribool::True);
}

#[test]
fn token_available_account_capabilities_not_subject_to_parental_supervision() {
    test_account_capabilities_subject_to_parental_supervision(false, Tribool::False);
}

#[test]
fn child_account_basic() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, CHILD);
    simulate_parental_supervision_check_complete(&f, CHILD, true);

    // Response was processed but observer is not notified as fetch results
    // haven't been returned yet.
    assert_eq!(f.take_events(), vec![]);
    let info = f.tracker().get_account_info(&key_account_id(CHILD));
    assert_eq!(info.is_child_account(), Tribool::True);
    simulate_token_revoked(&f, CHILD);
}

#[test]
fn child_account_with_secondary_edu() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, CHILD);
    simulate_parental_supervision_check_complete(&f, CHILD, true);

    simulate_token_available(&f, EDU);
    simulate_parental_supervision_check_complete(&f, EDU, false);

    // Response was processed but observer is not notified as fetch results
    // haven't been returned yet.
    assert_eq!(f.take_events(), vec![]);
    let info = f.tracker().get_account_info(&key_account_id(CHILD));
    assert_eq!(info.is_child_account(), Tribool::True);
    let info = f.tracker().get_account_info(&key_account_id(EDU));
    assert_ne!(info.is_child_account(), Tribool::True);
    simulate_token_revoked(&f, CHILD);
    simulate_token_revoked(&f, EDU);
}

#[test]
fn unsupervised_account_updated_and_revoked() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, CHILD);
    simulate_parental_supervision_check_complete(&f, CHILD, false);

    return_account_info_fetch_success(&f, CHILD);
    assert_eq!(
        f.take_events(),
        vec![updated(
            &key_account_id(CHILD),
            &key_gaia_id(CHILD),
            &key_email(CHILD)
        )]
    );
    let info = f.tracker().get_account_info(&key_account_id(CHILD));
    assert_eq!(info.is_child_account(), Tribool::False);
    simulate_token_revoked(&f, CHILD);
    assert_eq!(
        f.take_events(),
        vec![removed(
            &key_account_id(CHILD),
            &key_gaia_id(CHILD),
            &key_email(CHILD)
        )]
    );
}

#[test]
fn child_account_updated_and_revoked() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, CHILD);
    simulate_parental_supervision_check_complete(&f, CHILD, true);

    return_account_info_fetch_success(&f, CHILD);
    assert_eq!(
        f.take_events(),
        vec![updated(
            &key_account_id(CHILD),
            &key_gaia_id(CHILD),
            &key_email(CHILD)
        )]
    );
    let info = f.tracker().get_account_info(&key_account_id(CHILD));
    assert_eq!(info.is_child_account(), Tribool::True);
    simulate_token_revoked(&f, CHILD);
    assert_eq!(
        f.take_events(),
        vec![removed(
            &key_account_id(CHILD),
            &key_gaia_id(CHILD),
            &key_email(CHILD)
        )]
    );
}

#[test]
fn child_account_updated_twice_then_revoked() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, CHILD);
    return_account_info_fetch_success(&f, CHILD);

    // Since the account state is already valid, this will notify the observers
    // for the second time.
    simulate_parental_supervision_check_complete(&f, CHILD, true);

    let account_id = key_account_id(CHILD);
    let gaia_id = key_gaia_id(CHILD);
    let email = key_email(CHILD);
    assert_eq!(
        f.take_events(),
        vec![
            updated(&account_id, &gaia_id, &email),
            updated(&account_id, &gaia_id, &email),
        ]
    );
    simulate_token_revoked(&f, CHILD);
    assert_eq!(
        f.take_events(),
        vec![removed(&account_id, &gaia_id, &email)]
    );
}

#[test]
fn child_account_graduation() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, CHILD);

    // Set and verify this is a child account.
    simulate_parental_supervision_check_complete(&f, CHILD, true);

    let info = f.tracker().get_account_info(&key_account_id(CHILD));
    assert_eq!(info.is_child_account(), Tribool::True);
    return_account_info_fetch_success(&f, CHILD);
    assert_eq!(
        f.take_events(),
        vec![updated(
            &key_account_id(CHILD),
            &key_gaia_id(CHILD),
            &key_email(CHILD)
        )]
    );

    // Simulate an update to child account graduation based on capabilities
    // change to trigger `SetIsChildAccount`.
    f.tracker()
        .set_is_child_account(&key_account_id(CHILD), false);

    let info = f.tracker().get_account_info(&key_account_id(CHILD));
    assert_eq!(info.is_child_account(), Tribool::False);
    assert_eq!(
        f.take_events(),
        vec![updated(
            &key_account_id(CHILD),
            &key_gaia_id(CHILD),
            &key_email(CHILD)
        )]
    );

    simulate_token_revoked(&f, CHILD);
    assert_eq!(
        f.take_events(),
        vec![removed(
            &key_account_id(CHILD),
            &key_gaia_id(CHILD),
            &key_email(CHILD)
        )]
    );
}

#[test]
fn remove_account_before_image_fetch_done() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, ALPHA);
    return_account_info_fetch_success(&f, ALPHA);
    assert_eq!(
        f.take_events(),
        vec![updated(
            &key_account_id(ALPHA),
            &key_gaia_id(ALPHA),
            &key_email(ALPHA)
        )]
    );

    simulate_token_revoked(&f, ALPHA);
    return_account_image_fetch_failure(&f, ALPHA);
    assert_eq!(
        f.take_events(),
        vec![removed(
            &key_account_id(ALPHA),
            &key_gaia_id(ALPHA),
            &key_email(ALPHA)
        )]
    );
}

#[test]
fn advanced_protection_account_basic() {
    let mut f = Fixture::new(false);
    f.reset_tracker();

    simulate_token_available(&f, ADVANCED_PROTECTION);

    let account_id = key_account_id(ADVANCED_PROTECTION);
    f.tracker()
        .set_is_advanced_protection_account(&account_id, true);
    let info = f.tracker().get_account_info(&account_id);
    assert!(info.is_under_advanced_protection());

    f.tracker()
        .set_is_advanced_protection_account(&account_id, false);
    let info = f.tracker().get_account_info(&account_id);
    assert!(!info.is_under_advanced_protection());

    simulate_token_revoked(&f, ADVANCED_PROTECTION);
}

#[test]
fn remove_account_during_account_updates() {
    let mut f = Fixture::new(false);
    f.reset_tracker();
    let account_id = key_account_id(ALPHA);

    // Removal during `SetAccountInfoFromUserInfo()`.
    simulate_token_available(&f, ALPHA);
    test_remove_account_during_update(&mut f, ALPHA, |f| {
        return_account_info_fetch_success(f, ALPHA)
    });

    // Removal during `SetAccountCapabilities()`.
    simulate_token_available(&f, ALPHA);
    return_account_info_fetch_success(&f, ALPHA);
    test_remove_account_during_update(&mut f, ALPHA, |f| {
        return_account_capabilities_fetch_success(f, ALPHA)
    });

    // Removal during `SetCapabilityOverride()`.
    f.tracker().seed_account_info_from_gaia_id_and_email(
        &key_gaia_id(ALPHA),
        &key_email(ALPHA),
        None,
    );
    test_remove_account_during_update(&mut f, ALPHA, |f| {
        f.tracker().set_capability_override(
            &account_id,
            CAN_SHOW_HISTORY_NAME,
            Some(Tribool::True),
        );
    });

    // Removal during `SetIsChildAccount()`.
    f.tracker().seed_account_info_from_gaia_id_and_email(
        &key_gaia_id(ALPHA),
        &key_email(ALPHA),
        None,
    );
    test_remove_account_during_update(&mut f, ALPHA, |f| {
        f.tracker().set_is_child_account(&account_id, true);
    });

    // Removal during `SetIsAdvancedProtectionAccount()`.
    f.tracker().seed_account_info_from_gaia_id_and_email(
        &key_gaia_id(ALPHA),
        &key_email(ALPHA),
        None,
    );
    test_remove_account_during_update(&mut f, ALPHA, |f| {
        f.tracker()
            .set_is_advanced_protection_account(&account_id, true);
    });

    // Removal during `SeedAccountInfo()` with a non-empty avatar image and disk
    // persistence enabled.
    let dir = TempDir::new("remove-during-account-updates");
    f.create_tracker(dir.path());
    let image_url = key_picture_url_with_size(ALPHA);
    let seed_info = AccountInfoBuilder::new(&key_gaia_id(ALPHA), &key_email(ALPHA))
        .set_full_name(&key_full_name(ALPHA))
        .set_avatar_url(&key_picture_url(ALPHA))
        .set_last_downloaded_avatar_url_with_size(&image_url)
        .set_avatar_image(&create_image(24))
        .build(&f.features);
    test_remove_account_during_update(&mut f, ALPHA, |f| {
        f.tracker().seed_account_info(seed_info.clone());
    });

    // Flush the queued image writes and the replies while the tracker is alive.
    f.run_until_idle();
    assert!(f.tracker().get_accounts().is_empty());
    assert!(f.prefs.get_list(pref_names::ACCOUNT_INFO).is_empty());
    assert!(!f.tracker().get_image_path_for(account_id.as_str()).exists());
    f.delete_tracker();
}
