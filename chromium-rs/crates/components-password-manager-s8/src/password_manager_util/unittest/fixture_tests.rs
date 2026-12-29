// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fixture tests of `password_manager_util_unittest.cc`: the tests that use
//! the client, driver, store and form manager fakes of [`super::fakes`].

use super::fakes::*;
use super::*;
use chromium_base::feature::Feature;
use chromium_base::time::TestClock;
use components_autofill_s9::password_generation_util::PasswordGenerationType as GenerationType;
use components_feature_engagement_s1::device_auth_availability_checker::DeviceAuthAvailabilityChecker;
use components_password_manager_s1::common::password_manager_pref_names::BIOMETRIC_AUTHENTICATION_BEFORE_FILLING;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_forms, to_password_form,
};
use url_parse_s1::Url as Parser;
use url_s3::scheme_host_port::SchemeHostPort as Port;

/// A feature list with the given features set. The others keep their defaults.
fn feature_list(features: &[(&Feature, bool)]) -> FeatureList {
    let mut list = FeatureList::default();
    for (feature, enabled) in features {
        list.set_enabled(feature, *enabled);
    }
    list
}

/// The origin of `url`, as `url::Origin::Create`.
fn origin_of(url: &str) -> Origin {
    Origin::create(&Parser::default(), &gurl(url))
}

/// A client whose profile and account stores have the given errors. Sync is on
/// with passwords selected, as `EnableSyncForTestAccount` sets it.
fn client_with_store_errors(profile: ActionableError, account: ActionableError) -> FakeClient {
    let mut client = FakeClient::new(make_prefs(&[]));
    client.profile_store.error = profile;
    client.account_store.error = account;
    client.sync_service = Some(sync_service_with_passwords());
    client
}

/// A form manager for a form that saves to `store`, as the C++
/// `CreateFormManagerForStore` makes it.
fn form_manager_for_store(store: Store) -> FakeFormManager {
    let mut manager = FakeFormManager::new(PasswordForm::default());
    manager.store_for_saving = store;
    manager
}

// Manual generation.

#[test]
fn manual_generation() {
    let mut client = FakeClient::new(make_prefs(&[]));
    user_triggered_manual_generation_from_context_menu(
        &mut client,
        None::<&mut FakeContextMenuAutofillClient>,
        &Histograms::default(),
    );
    assert_eq!(
        *client.generated_passwords.borrow(),
        vec![GenerationType::kManual]
    );
}

#[test]
fn avoid_overlapping_autofill_menu_and_manual_generation() {
    // The C++ test shows a real popup and an IPH with `TestAutofillClient`,
    // which is in no crate. This port checks the two calls that hide them.
    let mut client = FakeClient::new(make_prefs(&[]));
    let mut autofill = FakeContextMenuAutofillClient::default();
    user_triggered_manual_generation_from_context_menu(
        &mut client,
        Some(&mut autofill),
        &Histograms::default(),
    );
    assert!(autofill.hidden_overlapping_suggestions);
    assert!(autofill.hidden_field_iph);
    assert_eq!(
        *client.generated_passwords.borrow(),
        vec![GenerationType::kManual]
    );
}

// IsAbleToSavePasswords. On Linux only the profile store is checked.

#[test]
fn is_able_to_save_passwords_syncing() {
    // The account store is blocked, so it would make the answer false if the
    // port checked it.
    let mut client =
        client_with_store_errors(ActionableError::NoError, ActionableError::Inactionable);
    assert!(is_able_to_save_passwords_for_client(&client));

    client.profile_store.error = ActionableError::Inactionable;
    assert!(!is_able_to_save_passwords_for_client(&client));
}

#[test]
fn is_able_to_save_passwords_not_syncing() {
    let mut client =
        client_with_store_errors(ActionableError::NoError, ActionableError::Inactionable);
    let mut sync_service = sync_service_with_passwords();
    sync_service.set_selected_types(&[]);
    client.sync_service = Some(sync_service);
    assert!(is_able_to_save_passwords_for_client(&client));

    client.profile_store.error = ActionableError::Inactionable;
    assert!(!is_able_to_save_passwords_for_client(&client));
}

// GetRecoverableErrorBlockingPasswordSaving and IsSavingBlockedByTrustedVaultError.

fn trusted_vault_and_passphrase_features() -> FeatureList {
    feature_list(&[
        (&PASSWORD_SAVE_IN_CONTEXT_ERROR_RESOLUTION, true),
        (&PASSWORD_SAVE_IN_CONTEXT_PASSPHRASE_ERROR_RESOLUTION, true),
    ])
}

#[test]
fn recoverable_error_prevents_saving_by_store() {
    use ActionableError::{Inactionable, NeedsPassphrase, NoError, TrustedVaultKeyNeeded};
    // (store for saving, profile error, account error, expected error)
    let cases: [(
        Store,
        ActionableError,
        ActionableError,
        Option<ActionableError>,
    ); 10] = [
        (Store::PROFILE_STORE, NoError, NoError, None),
        (Store::PROFILE_STORE, Inactionable, NoError, None),
        (
            Store::PROFILE_STORE,
            TrustedVaultKeyNeeded,
            NoError,
            Some(TrustedVaultKeyNeeded),
        ),
        (
            Store::ACCOUNT_STORE,
            NoError,
            TrustedVaultKeyNeeded,
            Some(TrustedVaultKeyNeeded),
        ),
        (
            Store::PROFILE_STORE | Store::ACCOUNT_STORE,
            TrustedVaultKeyNeeded,
            TrustedVaultKeyNeeded,
            Some(TrustedVaultKeyNeeded),
        ),
        (
            Store::PROFILE_STORE | Store::ACCOUNT_STORE,
            TrustedVaultKeyNeeded,
            Inactionable,
            None,
        ),
        (
            Store::PROFILE_STORE,
            NeedsPassphrase,
            NoError,
            Some(NeedsPassphrase),
        ),
        (
            Store::ACCOUNT_STORE,
            NoError,
            NeedsPassphrase,
            Some(NeedsPassphrase),
        ),
        (
            Store::PROFILE_STORE | Store::ACCOUNT_STORE,
            NeedsPassphrase,
            NeedsPassphrase,
            Some(NeedsPassphrase),
        ),
        (
            Store::PROFILE_STORE | Store::ACCOUNT_STORE,
            NeedsPassphrase,
            Inactionable,
            None,
        ),
    ];
    let features = trusted_vault_and_passphrase_features();
    for (store, profile_error, account_error, expected) in cases {
        let client = client_with_store_errors(profile_error, account_error);
        let form_manager = form_manager_for_store(store);
        assert_eq!(
            get_recoverable_error_blocking_password_saving(&client, Some(&form_manager), &features),
            expected,
            "store {store:?}, profile {profile_error:?}, account {account_error:?}"
        );
        assert_eq!(
            is_saving_blocked_by_trusted_vault_error(&client, Some(&form_manager), &features),
            expected == Some(TrustedVaultKeyNeeded),
            "store {store:?}, profile {profile_error:?}, account {account_error:?}"
        );
    }
}

#[test]
fn recoverable_error_password_sync_disabled() {
    let mut client = client_with_store_errors(
        ActionableError::TrustedVaultKeyNeeded,
        ActionableError::NoError,
    );
    client.sync_service = {
        let mut service = sync_service_with_passwords();
        service.set_selected_types(&[]);
        Some(service)
    };
    let features = trusted_vault_and_passphrase_features();
    let form_manager = form_manager_for_store(Store::PROFILE_STORE);
    assert!(!is_saving_blocked_by_trusted_vault_error(
        &client,
        Some(&form_manager),
        &features
    ));
    assert_eq!(
        get_recoverable_error_blocking_password_saving(&client, Some(&form_manager), &features),
        None
    );

    client.profile_store.error = ActionableError::NeedsPassphrase;
    assert!(!is_saving_blocked_by_trusted_vault_error(
        &client,
        Some(&form_manager),
        &features
    ));
    assert_eq!(
        get_recoverable_error_blocking_password_saving(&client, Some(&form_manager), &features),
        None
    );
}

#[test]
fn recoverable_error_local_password_update() {
    let client = client_with_store_errors(
        ActionableError::TrustedVaultKeyNeeded,
        ActionableError::NoError,
    );
    let mut form_manager = form_manager_for_store(Store::PROFILE_STORE);
    form_manager.is_password_update = true;
    form_manager.update_affects_google_account = false;
    let features = trusted_vault_and_passphrase_features();
    assert!(!is_saving_blocked_by_trusted_vault_error(
        &client,
        Some(&form_manager),
        &features
    ));
    assert_eq!(
        get_recoverable_error_blocking_password_saving(&client, Some(&form_manager), &features),
        None
    );
}

#[test]
fn recoverable_error_null_form_manager() {
    let client = client_with_store_errors(
        ActionableError::TrustedVaultKeyNeeded,
        ActionableError::NoError,
    );
    let features = trusted_vault_and_passphrase_features();
    assert!(!is_saving_blocked_by_trusted_vault_error(
        &client,
        None::<&FakeFormManager>,
        &features
    ));
    assert_eq!(
        get_recoverable_error_blocking_password_saving(
            &client,
            None::<&FakeFormManager>,
            &features
        ),
        None
    );
}

#[test]
fn recoverable_error_trusted_vault_feature_disabled() {
    let features = feature_list(&[
        (&PASSWORD_SAVE_IN_CONTEXT_ERROR_RESOLUTION, false),
        (&PASSWORD_SAVE_IN_CONTEXT_PASSPHRASE_ERROR_RESOLUTION, true),
    ]);
    let single_store = form_manager_for_store(Store::PROFILE_STORE);
    let client = client_with_store_errors(
        ActionableError::TrustedVaultKeyNeeded,
        ActionableError::NoError,
    );
    assert!(!is_saving_blocked_by_trusted_vault_error(
        &client,
        Some(&single_store),
        &features
    ));
    assert_eq!(
        get_recoverable_error_blocking_password_saving(&client, Some(&single_store), &features),
        None
    );

    let client =
        client_with_store_errors(ActionableError::NeedsPassphrase, ActionableError::NoError);
    assert_eq!(
        get_recoverable_error_blocking_password_saving(&client, Some(&single_store), &features),
        Some(ActionableError::NeedsPassphrase)
    );

    let both_stores = form_manager_for_store(Store::PROFILE_STORE | Store::ACCOUNT_STORE);
    let client = client_with_store_errors(
        ActionableError::TrustedVaultKeyNeeded,
        ActionableError::NeedsPassphrase,
    );
    assert_eq!(
        get_recoverable_error_blocking_password_saving(&client, Some(&both_stores), &features),
        None
    );
}

#[test]
fn recoverable_error_passphrase_feature_disabled() {
    let features = feature_list(&[
        (&PASSWORD_SAVE_IN_CONTEXT_ERROR_RESOLUTION, true),
        (&PASSWORD_SAVE_IN_CONTEXT_PASSPHRASE_ERROR_RESOLUTION, false),
    ]);
    let single_store = form_manager_for_store(Store::PROFILE_STORE);
    let client =
        client_with_store_errors(ActionableError::NeedsPassphrase, ActionableError::NoError);
    assert_eq!(
        get_recoverable_error_blocking_password_saving(&client, Some(&single_store), &features),
        None
    );

    let client = client_with_store_errors(
        ActionableError::TrustedVaultKeyNeeded,
        ActionableError::NoError,
    );
    assert!(is_saving_blocked_by_trusted_vault_error(
        &client,
        Some(&single_store),
        &features
    ));
    assert_eq!(
        get_recoverable_error_blocking_password_saving(&client, Some(&single_store), &features),
        Some(ActionableError::TrustedVaultKeyNeeded)
    );

    let both_stores = form_manager_for_store(Store::PROFILE_STORE | Store::ACCOUNT_STORE);
    let client = client_with_store_errors(
        ActionableError::NeedsPassphrase,
        ActionableError::TrustedVaultKeyNeeded,
    );
    assert!(!is_saving_blocked_by_trusted_vault_error(
        &client,
        Some(&both_stores),
        &features
    ));
    assert_eq!(
        get_recoverable_error_blocking_password_saving(&client, Some(&both_stores), &features),
        None
    );
}

#[test]
fn recoverable_error_mixed_trusted_vault_and_passphrase_returns_passphrase() {
    // The C++ test `MixedTrustedVaultAndPassphraseErrorsTriggersDcheck` runs
    // EXPECT_DCHECK_DEATH. The port has no DCHECK, so this test checks the
    // result that the C++ gives when DCHECKs are off: the passphrase check comes
    // first, so the passphrase error is returned.
    let features = feature_list(&[
        (&PASSWORD_SAVE_IN_CONTEXT_ERROR_RESOLUTION, true),
        (&PASSWORD_SAVE_IN_CONTEXT_PASSPHRASE_ERROR_RESOLUTION, true),
    ]);
    let both_stores = form_manager_for_store(Store::PROFILE_STORE | Store::ACCOUNT_STORE);
    let client = client_with_store_errors(
        ActionableError::TrustedVaultKeyNeeded,
        ActionableError::NeedsPassphrase,
    );
    assert_eq!(
        get_recoverable_error_blocking_password_saving(&client, Some(&both_stores), &features),
        Some(ActionableError::NeedsPassphrase)
    );
}

// ShouldShowTrustedVaultErrorInAutofill.

/// `IsGoogleDomainUrl` with `ALLOW_SUBDOMAIN`, for the hosts that the tests use.
fn is_google_domain(url: &GURL) -> bool {
    let host = String::from_utf8_lossy(&url.get_host()).into_owned();
    host == "google.com" || host.ends_with(".google.com")
}

/// The client of the `ShouldShowTrustedVaultErrorInAutofillTest` fixture: an
/// account store error, sync with passwords, and a page on `example.com`.
fn trusted_vault_client() -> FakeClient {
    let mut client = client_with_store_errors(
        ActionableError::NoError,
        ActionableError::TrustedVaultKeyNeeded,
    );
    client.last_committed_url = gurl("https://example.com/login");
    client
}

fn sign_in_error_resolution(enabled: bool) -> FeatureList {
    feature_list(&[(&PASSWORD_SIGN_IN_IN_CONTEXT_ERROR_RESOLUTION, enabled)])
}

#[test]
fn should_show_trusted_vault_error_feature_disabled() {
    let client = trusted_vault_client();
    assert!(!should_show_trusted_vault_error_in_autofill(
        Some(&client),
        None::<&FakeDriver>,
        &sign_in_error_resolution(false),
        &is_google_domain,
    ));
}

#[test]
fn should_show_trusted_vault_error_null_client() {
    assert!(!should_show_trusted_vault_error_in_autofill(
        None::<&FakeClient>,
        None::<&FakeDriver>,
        &sign_in_error_resolution(true),
        &is_google_domain,
    ));
}

#[test]
fn should_show_trusted_vault_error_off_the_record() {
    let mut client = trusted_vault_client();
    client.off_the_record = true;
    assert!(!should_show_trusted_vault_error_in_autofill(
        Some(&client),
        None::<&FakeDriver>,
        &sign_in_error_resolution(true),
        &is_google_domain,
    ));
}

#[test]
fn should_show_trusted_vault_error_excluded_urls() {
    let mut client = trusted_vault_client();
    for url in [
        "https://accounts.google.com/signin",
        "https://passwords.google.com/",
        "https://www.google.com/",
        "chrome://password-manager",
    ] {
        client.last_committed_url = gurl(url);
        assert!(
            !should_show_trusted_vault_error_in_autofill(
                Some(&client),
                None::<&FakeDriver>,
                &sign_in_error_resolution(true),
                &is_google_domain,
            ),
            "for {url}"
        );
    }
}

#[test]
fn should_show_trusted_vault_error_suppressed_on_embedded_google_subframe() {
    let client = trusted_vault_client();
    let driver = FakeDriver::new(
        gurl("https://accounts.google.com/signin"),
        origin_of("https://accounts.google.com"),
    );
    assert!(!should_show_trusted_vault_error_in_autofill(
        Some(&client),
        Some(&driver),
        &sign_in_error_resolution(true),
        &is_google_domain,
    ));
}

#[test]
fn should_show_trusted_vault_error_suppressed_on_opaque_subframe_origin() {
    let client = trusted_vault_client();
    let driver = FakeDriver::new(gurl("about:blank"), Origin::default());
    assert!(!should_show_trusted_vault_error_in_autofill(
        Some(&client),
        Some(&driver),
        &sign_in_error_resolution(true),
        &is_google_domain,
    ));
}

#[test]
fn should_show_trusted_vault_error_allowed_on_same_origin_about_blank_subframe() {
    let client = trusted_vault_client();
    let driver = FakeDriver::new(gurl("about:blank"), origin_of("https://example.com"));
    assert!(should_show_trusted_vault_error_in_autofill(
        Some(&client),
        Some(&driver),
        &sign_in_error_resolution(true),
        &is_google_domain,
    ));
}

#[test]
fn should_show_trusted_vault_error_account_store_error() {
    let client = trusted_vault_client();
    assert!(should_show_trusted_vault_error_in_autofill(
        Some(&client),
        None::<&FakeDriver>,
        &sign_in_error_resolution(true),
        &is_google_domain,
    ));
}

#[test]
fn should_show_trusted_vault_error_profile_store_error() {
    let mut client = trusted_vault_client();
    client.account_store.error = ActionableError::NoError;
    client.profile_store.error = ActionableError::TrustedVaultKeyNeeded;
    assert!(should_show_trusted_vault_error_in_autofill(
        Some(&client),
        None::<&FakeDriver>,
        &sign_in_error_resolution(true),
        &is_google_domain,
    ));
}

#[test]
fn should_show_trusted_vault_error_sync_service_error() {
    let mut client = trusted_vault_client();
    client.account_store.error = ActionableError::NoError;
    if let Some(sync_service) = client.sync_service.as_mut() {
        // `SetTrustedVaultKeyRequired(true)` of the test settings.
        sync_service.settings.trusted_vault_key_required = true;
        sync_service.user_actionable_error =
            crate::sync_service::UserActionableError::NeedsTrustedVaultKeyForPasswords;
    }
    assert!(should_show_trusted_vault_error_in_autofill(
        Some(&client),
        None::<&FakeDriver>,
        &sign_in_error_resolution(true),
        &is_google_domain,
    ));
}

#[test]
fn should_show_trusted_vault_error_no_error() {
    let mut client = trusted_vault_client();
    client.account_store.error = ActionableError::NoError;
    assert!(!should_show_trusted_vault_error_in_autofill(
        Some(&client),
        None::<&FakeDriver>,
        &sign_in_error_resolution(true),
        &is_google_domain,
    ));
}

#[test]
fn should_show_trusted_vault_error_password_sync_disabled() {
    let mut client = trusted_vault_client();
    if let Some(sync_service) = client.sync_service.as_mut() {
        sync_service.set_selected_types(&[]);
    }
    assert!(!should_show_trusted_vault_error_in_autofill(
        Some(&client),
        None::<&FakeDriver>,
        &sign_in_error_resolution(true),
        &is_google_domain,
    ));
}

// Biometric authentication before filling.

#[test]
fn should_show_biometric_promo_with_killswitch_enabled() {
    let features = feature_list(&[(&DEVICE_REAUTH_REFACTOR, true)]);
    let mut client = FakeClient::new(make_prefs(&[BIOMETRIC_AUTHENTICATION_BEFORE_FILLING]));
    client.device_checker = Some(Box::new(FakeDeviceAuth {
        can_authenticate_with_biometrics: true,
    }) as Box<dyn DeviceAuthAvailabilityChecker>);
    assert!(should_show_biometric_authentication_before_filling_promo(
        Some(&mut client),
        &features
    ));
}

#[test]
fn should_show_biometric_promo_with_killswitch_disabled() {
    let features = feature_list(&[(&DEVICE_REAUTH_REFACTOR, false)]);
    let mut client = FakeClient::new(make_prefs(&[BIOMETRIC_AUTHENTICATION_BEFORE_FILLING]));
    client.device_authenticator = Some(Box::new(FakeDeviceAuth {
        can_authenticate_with_biometrics: true,
    }));
    assert!(should_show_biometric_authentication_before_filling_promo(
        Some(&mut client),
        &features
    ));
}

// IsLocalPasswordUpdate.

/// The pending form of the `IsLocalPasswordUpdateTest` fixture.
fn pending_form() -> PasswordForm {
    form_with_username("Username")
}

fn local_update_manager(matches: Vec<StoredCredential>) -> FakeFormManager {
    let mut manager = FakeFormManager::new(pending_form());
    manager.best_matches = matches;
    manager
}

#[test]
fn is_local_password_update_null_form_manager() {
    assert!(!is_local_password_update(None::<&FakeFormManager>));
}

#[test]
fn is_local_password_update_returns_true_for_local_password_update() {
    let mut manager = local_update_manager(Vec::new());
    manager.is_password_update = true;
    manager.update_affects_google_account = false;
    assert!(is_local_password_update(Some(&manager)));
}

#[test]
fn is_local_password_update_returns_false_for_account_password_update() {
    let mut manager = local_update_manager(Vec::new());
    manager.is_password_update = true;
    manager.update_affects_google_account = true;
    assert!(!is_local_password_update(Some(&manager)));
}

#[test]
fn is_local_password_update_returns_false_when_no_best_matches() {
    let manager = local_update_manager(Vec::new());
    assert!(!is_local_password_update(Some(&manager)));
}

#[test]
fn is_local_password_update_returns_true_for_exact_local_match_with_same_password() {
    let manager = local_update_manager(vec![make_stored_credential(
        "Username",
        "12345",
        Store::PROFILE_STORE,
        MatchType::EXACT,
    )]);
    assert!(is_local_password_update(Some(&manager)));
}

#[test]
fn is_local_password_update_returns_false_for_dual_store_match_with_same_password() {
    let manager = local_update_manager(vec![make_stored_credential(
        "Username",
        "12345",
        Store::PROFILE_STORE | Store::ACCOUNT_STORE,
        MatchType::EXACT,
    )]);
    assert!(!is_local_password_update(Some(&manager)));
}

#[test]
fn is_local_password_update_returns_false_when_exact_account_match_has_different_password() {
    let manager = local_update_manager(vec![
        make_stored_credential("Username", "12345", Store::PROFILE_STORE, MatchType::EXACT),
        make_stored_credential(
            "Username",
            "old_password",
            Store::ACCOUNT_STORE,
            MatchType::EXACT,
        ),
    ]);
    assert!(!is_local_password_update(Some(&manager)));
}

#[test]
fn is_local_password_update_returns_false_for_local_psl_match_with_different_password() {
    let manager = local_update_manager(vec![make_stored_credential(
        "Username",
        "old_password",
        Store::PROFILE_STORE,
        MatchType::PSL,
    )]);
    assert!(!is_local_password_update(Some(&manager)));
}

#[test]
fn is_local_password_update_returns_false_when_empty_username_matches_account_by_password() {
    let mut manager = local_update_manager(vec![
        make_stored_credential("", "12345", Store::PROFILE_STORE, MatchType::EXACT),
        make_stored_credential("Username", "12345", Store::ACCOUNT_STORE, MatchType::EXACT),
    ]);
    manager.pending.username_value.clear();
    assert!(!is_local_password_update(Some(&manager)));
}

#[test]
fn is_local_password_update_returns_false_for_change_submission_with_psl_account_match() {
    let mut manager = local_update_manager(vec![
        make_stored_credential("Username", "12345", Store::PROFILE_STORE, MatchType::EXACT),
        make_stored_credential(
            "Username",
            "old_password",
            Store::ACCOUNT_STORE,
            MatchType::PSL,
        ),
    ]);
    manager.pending.r#type = Type::ChangeSubmission;
    assert!(!is_local_password_update(Some(&manager)));
}

#[test]
fn is_local_password_update_returns_false_for_federated_credential() {
    let mut manager = local_update_manager(vec![make_stored_credential(
        "Username",
        "12345",
        Store::PROFILE_STORE,
        MatchType::EXACT,
    )]);
    manager.pending.federation_origin =
        Port::from_gurl(&Parser::default(), &gurl(TEST_FEDERATION_URL));
    assert!(!is_local_password_update(Some(&manager)));
}

#[test]
fn is_local_password_update_returns_false_for_generated_password() {
    let mut manager = local_update_manager(vec![make_stored_credential(
        "Username",
        "12345",
        Store::PROFILE_STORE,
        MatchType::EXACT,
    )]);
    manager.pending.r#type = Type::Generated;
    assert!(!is_local_password_update(Some(&manager)));
}

// IsFillingEnabledForFrame and CheckFillingEnabledForFrame.

#[test]
fn is_filling_enabled_for_frame_same_origin_checks_once() {
    let frame_url = gurl("https://example.com/change-password");
    let origin = Origin::create(&Parser::default(), &frame_url);
    let driver = FakeDriver::new(frame_url.clone(), origin.clone());
    let mut client = FakeClient::new(make_prefs(&[]));
    client.last_committed_url = frame_url;

    assert!(is_filling_enabled_for_frame(&client, &driver));
    assert_eq!(*client.filling_checks.borrow(), vec![origin]);
}

/// The client and the cross-origin subframe of the `CheckFillingEnabledForFrameTest`
/// fixture.
fn cross_origin_subframe() -> (FakeClient, FakeDriver, Origin, Origin) {
    let mut client = FakeClient::new(make_prefs(&[]));
    client.last_committed_url = gurl("https://example.com");
    let main_origin = origin_of("https://example.com");
    let subframe_url = gurl("https://accounts.example.com/change");
    let subframe_origin = Origin::create(&Parser::default(), &subframe_url);
    let driver = FakeDriver::new(subframe_url, subframe_origin.clone());
    (client, driver, main_origin, subframe_origin)
}

#[test]
fn check_filling_enabled_for_frame_cross_origin_subframe_both_enabled() {
    let (client, driver, main_origin, subframe_origin) = cross_origin_subframe();
    assert_eq!(
        check_filling_enabled_for_frame(&client, &driver),
        FrameFillingStatus::Allowed
    );
    assert_eq!(
        *client.filling_checks.borrow(),
        vec![subframe_origin, main_origin]
    );
}

#[test]
fn check_filling_enabled_for_frame_cross_origin_subframe_main_frame_disabled() {
    let (mut client, driver, main_origin, subframe_origin) = cross_origin_subframe();
    client.disabled_origins = vec![main_origin.clone()];
    assert_eq!(
        check_filling_enabled_for_frame(&client, &driver),
        FrameFillingStatus::MainFrameDisabled
    );
    assert_eq!(
        *client.filling_checks.borrow(),
        vec![subframe_origin, main_origin]
    );
}

#[test]
fn check_filling_enabled_for_frame_subframe_disabled_short_circuits() {
    let (mut client, driver, _main_origin, subframe_origin) = cross_origin_subframe();
    client.disabled_origins = vec![subframe_origin.clone()];
    assert_eq!(
        check_filling_enabled_for_frame(&client, &driver),
        FrameFillingStatus::TargetFrameDisabled
    );
    // The main frame is not asked when the subframe is disabled.
    assert_eq!(*client.filling_checks.borrow(), vec![subframe_origin]);
}

// FindChangedPasswordLoginWithBackup.

#[test]
fn find_login_with_changed_password() {
    let submitted_form = PasswordForm {
        username_value: u("username"),
        password_value: pw("password"),
        ..PasswordForm::default()
    };
    let mut backup_password_match = submitted_form.clone();
    backup_password_match.set_password_backup_note(&u("backup_password"), &TestClock::default());
    backup_password_match.r#type = Type::ChangeSubmission;

    let mut manager = FakeFormManager::new(submitted_form);
    manager.best_matches = from_password_forms(vec![backup_password_match.clone()]);

    let found = find_changed_password_login_with_backup(&manager);
    assert_eq!(found.map(to_password_form), Some(backup_password_match));
}
