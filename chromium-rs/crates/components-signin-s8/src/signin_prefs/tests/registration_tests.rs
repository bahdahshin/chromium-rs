// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The test that writes every pref and checks that each one is registered with
//! the matching type. Ported from `signin_prefs_unittest.cc`.

use super::*;
use std::collections::BTreeSet;

/// One registered pref path: the parent keys and the key.
type PrefPath = (Vec<String>, String);

/// `VerifyAndCollectDictEntriesAreRegistered`: every entry of `dict` must be a
/// registered pref (or a registered dict), and every leaf value must have the
/// registered type. The visited paths are collected in `observed`.
fn verify_and_collect_dict_entries_are_registered(
    dict: &Dict,
    parents: &mut Vec<String>,
    is_multiple_accounts: bool,
    observed: &mut BTreeSet<PrefPath>,
) {
    let pass = pass_key();
    for (key, value) in dict {
        observed.insert((parents.clone(), key.clone()));
        let parent_refs: Vec<&str> = parents.iter().map(String::as_str).collect();
        let descriptor = if is_multiple_accounts {
            SigninPrefsRegistry::find_multiple_accounts(pass, &parent_refs, key)
        } else {
            SigninPrefsRegistry::find(pass, &parent_refs, key)
        };
        if let Value::Dict(child) = value {
            assert!(descriptor.is_some(), "unregistered dict: {key}");
            if let Some(descriptor) = descriptor {
                assert_eq!(descriptor.value_type, ValueType::Dict);
            }
            parents.push(key.clone());
            verify_and_collect_dict_entries_are_registered(
                child,
                parents,
                is_multiple_accounts,
                observed,
            );
            parents.pop();
        } else {
            let valid = if is_multiple_accounts {
                SigninPrefsRegistry::is_valid_multiple_accounts_value(
                    pass,
                    &parent_refs,
                    key,
                    value,
                )
            } else {
                SigninPrefsRegistry::is_valid_value(pass, &parent_refs, key, value)
            };
            assert!(valid, "unregistered or type-mismatched key: {key}");
        }
    }
}

/// The paths of `prefs`, as the test compares them.
fn collect_registered(prefs: &[PrefDescriptor]) -> BTreeSet<PrefPath> {
    prefs
        .iter()
        .map(|pref| {
            (
                pref.parent_keys()
                    .iter()
                    .map(|key| key.to_string())
                    .collect(),
                pref.key.to_string(),
            )
        })
        .collect()
}

#[test]
fn all_written_prefs_are_registered_with_matching_type() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id_all_prefs");
    let now = base_time_now();
    let hash_source = hash_of("source_gaia_id");

    // Exercise all setters and mutators.
    prefs.set_chrome_signin_interception_user_choice(&gaia_id, ChromeSigninUserChoice::Signin);
    prefs.set_account_metrics_id(&gaia_id, 7);
    prefs.set_account_metrics_id_capped(&gaia_id);
    prefs.set_chrome_last_signin_time(&gaia_id, now);
    prefs.set_chrome_last_signout_time(&gaia_id, now);
    prefs.set_chrome_signin_interception_last_bubble_decline_time(&gaia_id, now);
    prefs.increment_chrome_signin_bubble_reprompt_count(&gaia_id);
    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id);
    prefs.increment_password_signin_promo_impression_count(&gaia_id);
    prefs.increment_address_signin_promo_impression_count(&gaia_id);
    prefs.increment_bookmark_signin_promo_impression_count(&gaia_id);
    prefs.increment_bookmark_manager_signin_promo_impression_count(&gaia_id);
    prefs.increment_bookmark_manager_signin_promo_dismiss_count(&gaia_id);
    prefs.increment_search_ai_mode_signin_promo_impression_count(&gaia_id);
    prefs.increment_autofill_signin_promo_dismiss_count(&gaia_id);
    prefs.increment_search_ai_mode_signin_promo_dismiss_count(&gaia_id);
    prefs.set_extensions_explicit_browser_signin(&gaia_id, true);
    prefs.set_bookmarks_explicit_browser_signin(&gaia_id, true);
    // DeviceSignalsPermanentConsentReceived is Android only.
    prefs.set_policy_disclaimer_last_registration_failure_time(&gaia_id, now);
    prefs.set_search_ai_mode_signin_promo_last_impression_time(&gaia_id, now);
    prefs.increment_history_page_history_sync_promo_shown_count(&gaia_id);
    prefs.set_history_page_history_sync_promo_last_dismissed_timestamp(&gaia_id, now);
    prefs.set_history_page_history_sync_promo_shown_after_dismissal(&gaia_id);
    prefs.increment_bookmark_batch_upload_promo_dismiss_count_with_last_time(&gaia_id);
    prefs.set_batch_upload_last_upload_remaining_local_data_count(&gaia_id, 4);
    prefs.set_account_switching_tag(&gaia_id, AccountSwitchingTag::SwitchedBack, now);
    prefs.set_account_switching_source_account_hash(&gaia_id, &hash_source);
    prefs.set_google_web_active_days(&gaia_id, 0b101, now);

    // AvatarButtonPromoCountDictionary prefs, through the typed SigninPrefs methods.
    prefs.increment_avatar_button_history_sync_promo_shown_count(&gaia_id);
    prefs.increment_avatar_button_history_sync_promo_used_count(&gaia_id);
    prefs.increment_avatar_button_batch_upload_promo_shown_count(&gaia_id);
    prefs.increment_avatar_button_batch_upload_promo_used_count(&gaia_id);
    prefs.increment_avatar_button_batch_upload_bookmark_promo_shown_count(&gaia_id);
    prefs.increment_avatar_button_batch_upload_bookmark_promo_used_count(&gaia_id);
    prefs.increment_avatar_button_batch_upload_windows10_depreciation_promo_shown_count(&gaia_id);
    prefs.increment_avatar_button_batch_upload_windows10_depreciation_promo_used_count(&gaia_id);
    prefs.increment_avatar_button_signin_promo_shown_count(&gaia_id);
    prefs.increment_avatar_button_signin_promo_used_count(&gaia_id);
    prefs.set_avatar_button_signin_promo_last_shown_time(&gaia_id, now);

    // Multi-account AccountSwitchingPromo prefs, through the typed SigninPrefs methods.
    let second_gaia_id = gaia("gaia_id_all_prefs_second");
    prefs.increment_account_switching_promo_explicit_dismissal_count(&gaia_id, &second_gaia_id);
    prefs.set_account_switching_promo_suppressed_by_switch(&gaia_id, &second_gaia_id);
    prefs.set_account_switching_switch_back_window_start_time(&gaia_id, &second_gaia_id, now);
    prefs.increment_account_switching_switch_back_count(&gaia_id, &second_gaia_id);

    let surfaces = [
        CrossDevicePromoSurface::History,
        CrossDevicePromoSurface::BookmarkSave,
        CrossDevicePromoSurface::PasswordSave,
        CrossDevicePromoSurface::AddressSave,
        CrossDevicePromoSurface::PaymentSave,
    ];
    let promo_state = CrossDevicePromoState {
        shown_count: 2,
        dismissed_count: 1,
        last_dismissed_time: Some(now),
    };
    for surface in surfaces {
        prefs.set_cross_device_promo_state(&gaia_id, surface, &promo_state);
    }

    // Read every value back.
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&gaia_id),
        ChromeSigninUserChoice::Signin
    );
    assert_eq!(prefs.get_account_metrics_id(&gaia_id), Some(7));
    assert!(prefs.is_account_metrics_id_capped(&gaia_id));
    assert_eq!(prefs.get_chrome_last_signin_time(&gaia_id), Some(now));
    assert_eq!(prefs.get_chrome_last_signout_time(&gaia_id), Some(now));
    assert_eq!(
        prefs.get_chrome_signin_interception_last_bubble_decline_time(&gaia_id),
        Some(now)
    );
    assert_eq!(prefs.get_chrome_signin_bubble_reprompt_count(&gaia_id), 1);
    assert_eq!(
        prefs.get_chrome_signin_interception_dismiss_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_password_signin_promo_impression_count(&gaia_id),
        1
    );
    assert_eq!(prefs.get_address_signin_promo_impression_count(&gaia_id), 1);
    assert_eq!(
        prefs.get_bookmark_signin_promo_impression_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_bookmark_manager_signin_promo_impression_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_bookmark_manager_signin_promo_dismiss_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_search_ai_mode_signin_promo_impression_count(&gaia_id),
        1
    );
    assert_eq!(prefs.get_autofill_signin_promo_dismiss_count(&gaia_id), 1);
    assert_eq!(
        prefs.get_search_ai_mode_signin_promo_dismiss_count(&gaia_id),
        1
    );
    assert!(prefs.get_extensions_explicit_browser_signin(&gaia_id));
    assert!(prefs.get_bookmarks_explicit_browser_signin(&gaia_id));
    assert_eq!(
        prefs.get_policy_disclaimer_last_registration_failure_time(&gaia_id),
        Some(now)
    );
    assert_eq!(
        prefs.get_search_ai_mode_signin_promo_last_impression_time(&gaia_id),
        Some(now)
    );
    assert_eq!(
        prefs.get_history_page_history_sync_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_history_page_history_sync_promo_last_dismissed_timestamp(&gaia_id),
        Some(now)
    );
    assert!(prefs.get_history_page_history_sync_promo_shown_after_dismissal(&gaia_id));
    let (bookmark_batch_dismiss_count, bookmark_batch_dismiss_time) =
        prefs.get_bookmark_batch_upload_promo_dismiss_count_with_last_time(&gaia_id);
    assert_eq!(bookmark_batch_dismiss_count, 1);
    assert!(bookmark_batch_dismiss_time.is_some());
    assert_eq!(
        prefs.get_batch_upload_last_upload_remaining_local_data_count(&gaia_id),
        Some(4)
    );
    assert_eq!(
        prefs.get_account_switching_tag(&gaia_id),
        AccountSwitchingTag::SwitchedBack
    );
    assert_eq!(prefs.get_account_switching_time(&gaia_id), Some(now));
    assert_eq!(
        prefs.find_account_switched_from(&hash_source),
        Some(gaia_id.clone())
    );
    assert_eq!(prefs.get_google_web_active_days_bitmask(&gaia_id), 0b101);
    assert_eq!(prefs.get_google_web_last_active_day(&gaia_id), Some(now));
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_used_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_promo_used_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_bookmark_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_bookmark_promo_used_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_windows10_depreciation_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_windows10_depreciation_promo_used_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_signin_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(prefs.get_avatar_button_signin_promo_used_count(&gaia_id), 1);
    assert_eq!(
        prefs.get_avatar_button_signin_promo_last_shown_time(&gaia_id),
        Some(now)
    );
    assert_eq!(
        prefs.get_account_switching_promo_explicit_dismissal_count(&second_gaia_id, &gaia_id),
        1
    );
    assert!(prefs.is_account_switching_promo_suppressed_by_switch(&second_gaia_id, &gaia_id));
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&second_gaia_id, &gaia_id),
        Some(now)
    );
    assert_eq!(
        prefs.get_account_switching_switch_back_count(&second_gaia_id, &gaia_id),
        1
    );
    for surface in surfaces {
        assert_eq!(
            prefs.get_cross_device_promo_state(&gaia_id, surface),
            promo_state
        );
    }

    // Walk the stored dicts and check each entry against the registry.
    let accessor = SigninPrefsAccessor::new(&fixture.service, pass_key());
    let accounts = accessor.get_account_prefs_dict();
    let account_dict = dict_at(&accounts, gaia_id.as_str()).expect("the account has a dict");
    let mut observed_single = BTreeSet::new();
    verify_and_collect_dict_entries_are_registered(
        account_dict,
        &mut Vec::new(),
        false,
        &mut observed_single,
    );

    let multi_list = accessor.get_multiple_accounts_prefs_list();
    assert_eq!(multi_list.len(), 1);
    let multi_prefs = multi_list[0]
        .as_dict()
        .and_then(|entry| entry.get("prefs"))
        .and_then(Value::as_dict)
        .expect("the entry has prefs");
    let mut observed_multi = BTreeSet::new();
    verify_and_collect_dict_entries_are_registered(
        multi_prefs,
        &mut Vec::new(),
        true,
        &mut observed_multi,
    );

    let pass = pass_key();
    assert_eq!(
        observed_single,
        collect_registered(SigninPrefsRegistry::get_all(pass))
    );
    assert_eq!(
        observed_multi,
        collect_registered(SigninPrefsRegistry::get_all_multiple_accounts(pass))
    );
}
