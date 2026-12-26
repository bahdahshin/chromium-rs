// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests that call `SigninPrefsAccessor` directly, and the checks that the C++
//! `EXPECT_CHECK_DEATH` tests make. Ported from `signin_prefs_unittest.cc`.

use super::*;

/// `SigninPrefsAccessor` for the fixture's service.
fn accessor(fixture: &Fixture) -> SigninPrefsAccessor<'_> {
    SigninPrefsAccessor::new(&fixture.service, pass_key())
}

/// `kSigninAccountPrefs`: the user store's value of the accounts pref.
fn user_accounts_pref(fixture: &Fixture) -> Option<Value> {
    fixture.store.get_value(SIGNIN_ACCOUNT_PREFS)
}

#[test]
fn clear_pref_ignores_values_outside_user_store() {
    let (service, store, recommended) = make_signin_service_with_recommended();
    let registrar = PrefChangeRegistrar::default();
    registrar.init(&service);
    let fixture = Fixture {
        service,
        store,
        registrar,
    };
    let gaia_id = gaia("gaia_id_recommended");
    let time = Time::from_time_t(1_700_000_000);

    let mut accounts = Dict::new();
    let history = ensure_dict(
        ensure_dict(
            ensure_dict(&mut accounts, gaia_id.as_str()),
            keys::CROSS_DEVICE_PROMO_PREFS,
        ),
        keys::CROSS_DEVICE_PROMO_HISTORY_DICT_KEY,
    );
    history.insert(
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY.to_string(),
        time_to_value(time),
    );
    recommended.set_value(SIGNIN_ACCOUNT_PREFS, Value::Dict(accounts), 0);

    let surface = CrossDevicePromoSurface::History;
    assert_eq!(
        fixture
            .prefs()
            .get_cross_device_promo_state(&gaia_id, surface)
            .last_dismissed_time,
        Some(time)
    );
    assert!(!accessor(&fixture).clear_pref(
        &gaia_id,
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS,
    ));
    assert_eq!(
        fixture
            .prefs()
            .get_cross_device_promo_state(&gaia_id, surface)
            .last_dismissed_time,
        Some(time)
    );
    assert!(user_accounts_pref(&fixture).is_none());
}

#[test]
fn clear_pref_ignores_non_dict_accounts_pref() {
    let fixture = Fixture::new();
    let gaia_id = gaia("gaia_id_corrupted");
    fixture
        .store
        .set_value(SIGNIN_ACCOUNT_PREFS, Value::Int(42), 0);
    assert!(!accessor(&fixture).clear_pref(
        &gaia_id,
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS,
    ));
    fixture
        .prefs()
        .clear_chrome_signin_bubble_reprompt_count(&gaia_id);
    assert_eq!(
        fixture
            .prefs()
            .get_chrome_signin_bubble_reprompt_count(&gaia_id),
        0
    );
}

#[test]
fn signin_prefs_accessor_direct_operations() {
    let fixture = Fixture::new();
    let accessor = accessor(&fixture);
    let gaia_id = gaia("accessor_test_gaia");
    let dismiss = keys::CHROME_SIGNIN_INTERCEPTION_DISMISS_COUNT;
    let (calls, callback) = counting_callback();
    SigninPrefs::observe_signin_prefs_changes(&fixture.registrar, callback);

    // ClearPref returns false and does not notify when the account or key does not exist.
    assert!(!accessor.clear_pref(&gaia_id, dismiss, &[]));
    assert_eq!(calls.get(), 0);

    // SetValue sets a registered leaf value.
    accessor.set_value(&gaia_id, dismiss, Value::Int(42), &[]);
    assert_eq!(calls.get(), 1);
    calls.set(0);
    assert_eq!(accessor.get_int_pref(&gaia_id, dismiss, &[]), 42);

    // ClearPref removes the key and returns true.
    assert!(accessor.clear_pref(&gaia_id, dismiss, &[]));
    assert_eq!(calls.get(), 1);
    calls.set(0);
    assert_eq!(accessor.get_int_pref(&gaia_id, dismiss, &[]), 0);

    // A second ClearPref returns false and does not notify.
    assert!(!accessor.clear_pref(&gaia_id, dismiss, &[]));
    assert_eq!(calls.get(), 0);

    // SetValue with a valid timestamp string.
    let now = base_time_now();
    accessor.set_value(
        &gaia_id,
        keys::CHROME_LAST_SIGNOUT_TIME,
        time_to_value(now),
        &[],
    );
    assert_eq!(calls.get(), 1);
    calls.set(0);
    assert_eq!(
        accessor.get_time_pref(&gaia_id, keys::CHROME_LAST_SIGNOUT_TIME, &[]),
        Some(now)
    );

    // IncrementIntPref clamps at INT_MAX.
    accessor.set_int_pref(&gaia_id, dismiss, i32::MAX, &[]);
    assert_eq!(calls.get(), 1);
    calls.set(0);
    assert_eq!(
        accessor.increment_int_pref(&gaia_id, dismiss, &[]),
        i32::MAX
    );
    assert_eq!(calls.get(), 1);
    calls.set(0);
    assert_eq!(accessor.get_int_pref(&gaia_id, dismiss, &[]), i32::MAX);

    // Nested pref access (CrossDevice history promo) and clearing a dict subtree.
    let history = &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS;
    accessor.set_value(
        &gaia_id,
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
        Value::Int(5),
        history,
    );
    assert_eq!(calls.get(), 1);
    calls.set(0);
    assert_eq!(
        accessor.get_int_pref(&gaia_id, keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY, history),
        5
    );
    assert!(accessor.clear_pref(&gaia_id, keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY, history));
    assert_eq!(
        accessor.get_int_pref(&gaia_id, keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY, history),
        0
    );
    assert!(accessor.clear_pref(&gaia_id, keys::CROSS_DEVICE_PROMO_PREFS, &[]));
    assert_eq!(calls.get(), 2);
    calls.set(0);

    // ClearPrefForAllAccounts removes the key across accounts with one notification.
    let gaia_id2 = gaia("accessor_test_gaia_2");
    accessor.set_time_pref(&gaia_id, keys::CHROME_LAST_SIGNIN_TIME, now, &[]);
    accessor.set_time_pref(&gaia_id2, keys::CHROME_LAST_SIGNIN_TIME, now, &[]);
    assert_eq!(calls.get(), 2);
    calls.set(0);
    assert_eq!(
        accessor.clear_pref_for_all_accounts(keys::CHROME_LAST_SIGNIN_TIME, &[]),
        2
    );
    assert_eq!(calls.get(), 1);
    calls.set(0);
    assert!(accessor
        .get_time_pref(&gaia_id, keys::CHROME_LAST_SIGNIN_TIME, &[])
        .is_none());
    assert!(accessor
        .get_time_pref(&gaia_id2, keys::CHROME_LAST_SIGNIN_TIME, &[])
        .is_none());

    // With no account holding the key, ClearPrefForAllAccounts is a no-op.
    assert_eq!(
        accessor.clear_pref_for_all_accounts(keys::CHROME_LAST_SIGNIN_TIME, &[]),
        0
    );
    assert_eq!(calls.get(), 0);
}

#[test]
fn accessor_corrupted_accounts_pref_ignored_on_read_overwritten_on_write() {
    let fixture = Fixture::new();
    let accessor = accessor(&fixture);
    let gaia_id = gaia("gaia_id_corrupted");
    let time = Time::from_time_t(1_700_000_000);
    fixture
        .store
        .set_value(SIGNIN_ACCOUNT_PREFS, Value::Int(42), 0);
    assert!(matches!(user_accounts_pref(&fixture), Some(Value::Int(42))));

    // Reads are ignored: the accounts dict appears empty and every value kind
    // falls back to its default.
    assert!(accessor.get_account_prefs_dict().is_empty());
    assert!(!accessor.has_account_prefs(&gaia_id));
    assert_eq!(
        accessor.maybe_get_int_pref(
            &gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT,
            &[]
        ),
        None
    );
    assert_eq!(
        accessor.get_int_pref(
            &gaia_id,
            keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS
        ),
        0
    );
    assert!(!accessor.get_boolean_pref(
        &gaia_id,
        keys::EXTENSIONS_EXPLICIT_BROWSER_SIGNIN_ENABLED,
        &[]
    ));
    assert_eq!(
        accessor.get_time_pref(
            &gaia_id,
            keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
            &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS
        ),
        None
    );

    // Clears are a no-op and leave the corrupted value untouched.
    assert!(!accessor.clear_pref(
        &gaia_id,
        keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT,
        &[]
    ));
    assert!(!accessor.clear_pref(
        &gaia_id,
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS
    ));
    assert!(matches!(user_accounts_pref(&fixture), Some(Value::Int(42))));

    // A top-level write replaces the corrupted value with a dict that contains
    // only the written account and key.
    accessor.set_value(
        &gaia_id,
        keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT,
        Value::Int(3),
        &[],
    );
    assert_eq!(
        accessor.maybe_get_int_pref(
            &gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT,
            &[]
        ),
        Some(3)
    );
    assert!(accessor.has_account_prefs(&gaia_id));
    let mut expected_accounts = Dict::new();
    ensure_dict(&mut expected_accounts, gaia_id.as_str()).insert(
        keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT.to_string(),
        Value::Int(3),
    );
    assert!(
        matches!(user_accounts_pref(&fixture), Some(Value::Dict(ref dict)) if *dict == expected_accounts)
    );
    assert_eq!(accessor.get_account_prefs_dict(), expected_accounts);

    // Nested writes then build on the now valid dict.
    assert_eq!(
        accessor.increment_int_pref(
            &gaia_id,
            keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS
        ),
        1
    );
    accessor.set_time_pref(
        &gaia_id,
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        time,
        &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS,
    );
    assert_eq!(
        accessor.get_time_pref(
            &gaia_id,
            keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
            &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS
        ),
        Some(time)
    );
    let expected_account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    ensure_dict(expected_account, keys::AVATAR_BUTTON_PROMO_COUNT_DICTIONARY).insert(
        keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT.to_string(),
        Value::Int(1),
    );
    let history = ensure_dict(
        ensure_dict(expected_account, keys::CROSS_DEVICE_PROMO_PREFS),
        keys::CROSS_DEVICE_PROMO_HISTORY_DICT_KEY,
    );
    history.insert(
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY.to_string(),
        time_to_value(time),
    );
    assert_eq!(accessor.get_account_prefs_dict(), expected_accounts);
}

#[test]
fn accessor_corrupted_account_entry_ignored_on_read_overwritten_on_write() {
    let fixture = Fixture::new();
    let accessor = accessor(&fixture);
    let gaia_id = gaia("gaia_id_corrupted");
    let valid_gaia_id = gaia("gaia_id_valid");
    let time = Time::from_time_t(1_700_000_000);

    let mut expected_accounts = Dict::new();
    expected_accounts.insert(
        gaia_id.as_str().to_string(),
        Value::String("not_a_dict".to_string()),
    );
    ensure_dict(&mut expected_accounts, valid_gaia_id.as_str()).insert(
        keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT.to_string(),
        Value::Int(7),
    );
    fixture.store.set_value(
        SIGNIN_ACCOUNT_PREFS,
        Value::Dict(expected_accounts.clone()),
        0,
    );
    assert_eq!(accessor.get_account_prefs_dict(), expected_accounts);

    // Reads of the corrupted entry fall back to the defaults.
    assert_eq!(
        accessor.maybe_get_int_pref(
            &gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT,
            &[]
        ),
        None
    );
    assert_eq!(
        accessor.get_int_pref(
            &gaia_id,
            keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS
        ),
        0
    );
    assert!(!accessor.get_boolean_pref(
        &gaia_id,
        keys::EXTENSIONS_EXPLICIT_BROWSER_SIGNIN_ENABLED,
        &[]
    ));
    assert_eq!(
        accessor.get_time_pref(&gaia_id, keys::CHROME_LAST_SIGNOUT_TIME, &[]),
        None
    );
    assert_eq!(
        accessor.get_time_pref(
            &gaia_id,
            keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
            &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS
        ),
        None
    );

    // Clears are a no-op.
    assert!(!accessor.clear_pref(
        &gaia_id,
        keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT,
        &[]
    ));
    assert!(!accessor.clear_pref(
        &gaia_id,
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS
    ));
    assert_eq!(accessor.get_account_prefs_dict(), expected_accounts);

    // A nested write replaces the corrupted entry with a dict that holds only the written key.
    assert_eq!(
        accessor.increment_int_pref(
            &gaia_id,
            keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS
        ),
        1
    );
    let expected_account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    ensure_dict(expected_account, keys::AVATAR_BUTTON_PROMO_COUNT_DICTIONARY).insert(
        keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT.to_string(),
        Value::Int(1),
    );
    assert_eq!(accessor.get_account_prefs_dict(), expected_accounts);
    assert_eq!(
        accessor.maybe_get_int_pref(
            &valid_gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT,
            &[]
        ),
        Some(7)
    );

    // Writes of other kinds build on the now valid entry.
    accessor.set_boolean_pref(
        &gaia_id,
        keys::EXTENSIONS_EXPLICIT_BROWSER_SIGNIN_ENABLED,
        true,
        &[],
    );
    accessor.set_value(
        &gaia_id,
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        time_to_value(time),
        &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS,
    );
    assert!(accessor.get_boolean_pref(
        &gaia_id,
        keys::EXTENSIONS_EXPLICIT_BROWSER_SIGNIN_ENABLED,
        &[]
    ));
    assert_eq!(
        accessor.get_time_pref(
            &gaia_id,
            keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
            &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS
        ),
        Some(time)
    );
    let expected_account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    expected_account.insert(
        keys::EXTENSIONS_EXPLICIT_BROWSER_SIGNIN_ENABLED.to_string(),
        Value::Bool(true),
    );
    let history = ensure_dict(
        ensure_dict(expected_account, keys::CROSS_DEVICE_PROMO_PREFS),
        keys::CROSS_DEVICE_PROMO_HISTORY_DICT_KEY,
    );
    history.insert(
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY.to_string(),
        time_to_value(time),
    );
    assert_eq!(accessor.get_account_prefs_dict(), expected_accounts);
}

#[test]
fn accessor_corrupted_intermediate_dict_ignored_on_read_overwritten_on_write() {
    let fixture = Fixture::new();
    let accessor = accessor(&fixture);
    let gaia_id = gaia("gaia_id_corrupted");
    let time = Time::from_time_t(1_700_000_000);
    let history_parents = &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS;

    let mut expected_accounts = Dict::new();
    let expected_account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    expected_account.insert(
        keys::CHROME_SIGNIN_INTERCEPTION_USER_CHOICE.to_string(),
        Value::Int(ChromeSigninUserChoice::Signin as i32),
    );
    expected_account.insert(
        keys::AVATAR_BUTTON_PROMO_COUNT_DICTIONARY.to_string(),
        Value::String("not_a_dict".to_string()),
    );
    expected_account.insert(keys::CROSS_DEVICE_PROMO_PREFS.to_string(), Value::Int(42));
    fixture.store.set_value(
        SIGNIN_ACCOUNT_PREFS,
        Value::Dict(expected_accounts.clone()),
        0,
    );
    assert_eq!(accessor.get_account_prefs_dict(), expected_accounts);

    // Reads below the corrupted intermediates fall back to the defaults.
    assert_eq!(
        accessor.maybe_get_int_pref(
            &gaia_id,
            keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS
        ),
        None
    );
    assert_eq!(
        accessor.get_time_pref(
            &gaia_id,
            keys::AVATAR_BUTTON_SIGNIN_PROMO_LAST_SHOWN_TIME,
            &keys::AVATAR_BUTTON_PROMO_PARENTS
        ),
        None
    );
    assert_eq!(
        accessor.get_int_pref(
            &gaia_id,
            keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
            history_parents
        ),
        0
    );
    assert_eq!(
        accessor.get_int_pref(
            &gaia_id,
            keys::CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY,
            history_parents
        ),
        0
    );
    assert_eq!(
        accessor.get_time_pref(
            &gaia_id,
            keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
            history_parents
        ),
        None
    );
    assert_eq!(
        accessor.maybe_get_int_pref(&gaia_id, keys::CHROME_SIGNIN_INTERCEPTION_USER_CHOICE, &[]),
        Some(ChromeSigninUserChoice::Signin as i32)
    );

    // Clears below the corrupted intermediates are no-ops.
    assert!(!accessor.clear_pref(
        &gaia_id,
        keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT,
        &keys::AVATAR_BUTTON_PROMO_PARENTS
    ));
    assert!(!accessor.clear_pref(
        &gaia_id,
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        history_parents
    ));
    assert_eq!(accessor.get_account_prefs_dict(), expected_accounts);

    // A write under CrossDevicePromoPrefs replaces that intermediate with a dict.
    accessor.set_int_pref(
        &gaia_id,
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
        5,
        history_parents,
    );
    assert_eq!(
        accessor.get_int_pref(
            &gaia_id,
            keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
            history_parents
        ),
        5
    );
    let account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    account.remove(keys::CROSS_DEVICE_PROMO_PREFS);
    ensure_dict(
        ensure_dict(account, keys::CROSS_DEVICE_PROMO_PREFS),
        keys::CROSS_DEVICE_PROMO_HISTORY_DICT_KEY,
    )
    .insert(
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY.to_string(),
        Value::Int(5),
    );
    assert_eq!(accessor.get_account_prefs_dict(), expected_accounts);

    // Likewise for AvatarButtonPromoCountDictionary.
    assert_eq!(
        accessor.increment_int_pref(
            &gaia_id,
            keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS
        ),
        1
    );
    let account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    account.remove(keys::AVATAR_BUTTON_PROMO_COUNT_DICTIONARY);
    ensure_dict(account, keys::AVATAR_BUTTON_PROMO_COUNT_DICTIONARY).insert(
        keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT.to_string(),
        Value::Int(1),
    );
    assert_eq!(accessor.get_account_prefs_dict(), expected_accounts);

    // Depth-2 corruption: `history` is not a dict. Reads are ignored, and a
    // write replaces it with a dict that holds only the written key.
    fixture.edit_account_dict(|root| {
        ensure_dict(
            ensure_dict(root, gaia_id.as_str()),
            keys::CROSS_DEVICE_PROMO_PREFS,
        )
        .insert(
            "history".to_string(),
            Value::String("not_a_dict".to_string()),
        );
    });
    assert_eq!(
        accessor.get_int_pref(
            &gaia_id,
            keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
            history_parents
        ),
        0
    );
    accessor.set_time_pref(
        &gaia_id,
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        time,
        history_parents,
    );
    assert_eq!(
        accessor.get_time_pref(
            &gaia_id,
            keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
            history_parents
        ),
        Some(time)
    );
    let account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    let cross_device = ensure_dict(account, keys::CROSS_DEVICE_PROMO_PREFS);
    cross_device.remove("history");
    ensure_dict(cross_device, keys::CROSS_DEVICE_PROMO_HISTORY_DICT_KEY).insert(
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY.to_string(),
        time_to_value(time),
    );
    assert_eq!(accessor.get_account_prefs_dict(), expected_accounts);
}

#[test]
fn signin_prefs_accessor_check_failures() {
    let fixture = Fixture::new();
    let accessor = accessor(&fixture);
    let gaia_id = gaia("accessor_death_test_gaia");
    // Unregistered key, on the typed path and on ClearPref.
    assert!(panics(|| accessor.set_int_pref(
        &gaia_id,
        "UnregisteredPrefKey",
        1,
        &[]
    )));
    assert!(panics(|| {
        accessor.clear_pref(&gaia_id, "UnregisteredPrefKey", &[]);
    }));
    // A registered leaf key under the wrong parents: ACCOUNT_METRICS_ID is only
    // registered at the top level of the account dictionary.
    assert!(panics(|| accessor.set_int_pref(
        &gaia_id,
        keys::ACCOUNT_METRICS_ID,
        1,
        &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS
    )));
    // Type mismatch: ACCOUNT_METRICS_ID is registered as an integer.
    assert!(panics(|| {
        accessor.get_boolean_pref(&gaia_id, keys::ACCOUNT_METRICS_ID, &[]);
    }));
    // SetValue with a malformed timestamp string.
    assert!(panics(|| accessor.set_value(
        &gaia_id,
        keys::CHROME_LAST_SIGNOUT_TIME,
        Value::String("not_a_valid_timestamp".to_string()),
        &[]
    )));
    // Empty GaiaId.
    assert!(panics(|| accessor.set_int_pref(
        &GaiaId::default(),
        keys::CHROME_SIGNIN_INTERCEPTION_DISMISS_COUNT,
        1,
        &[]
    )));
}

#[test]
fn multiple_accounts_accessor_invalid_gaia_ids_check_failures() {
    let fixture = Fixture::new();
    let accessor = accessor(&fixture);
    let account_b = gaia("gaia_b");
    assert!(panics(|| {
        accessor.get_multiple_accounts_int_pref(
            &BTreeSet::new(),
            keys::ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT,
        );
    }));
    assert!(panics(|| {
        accessor.increment_multiple_accounts_int_pref(
            &BTreeSet::from([account_b.clone()]),
            keys::ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT,
        );
    }));
}

#[test]
fn multiple_accounts_accessor_wrong_scope_check_failures() {
    let fixture = Fixture::new();
    let accessor = accessor(&fixture);
    let account_a = gaia("gaia_a");
    let account_b = gaia("gaia_b");
    assert!(panics(|| {
        accessor.increment_multiple_accounts_int_pref(
            &BTreeSet::from([account_a.clone(), account_b.clone()]),
            keys::CHROME_SIGNIN_INTERCEPTION_DISMISS_COUNT,
        );
    }));
    assert!(panics(|| {
        accessor.clear_multiple_accounts_pref_for_all_entries(keys::CHROME_LAST_SIGNIN_TIME);
    }));
    assert!(panics(|| {
        accessor.increment_int_pref(
            &account_a,
            keys::ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT,
            &[],
        );
    }));
    assert!(panics(|| {
        accessor.clear_pref(
            &account_a,
            keys::ACCOUNT_SWITCHING_PROMO_SUPPRESSED_BY_SWITCH,
            &[],
        );
    }));
    assert!(panics(|| {
        accessor
            .clear_pref_for_all_accounts(keys::ACCOUNT_SWITCHING_PROMO_SUPPRESSED_BY_SWITCH, &[]);
    }));
}

#[test]
fn multiple_accounts_accessor_type_mismatch_check_failures() {
    let fixture = Fixture::new();
    let accessor = accessor(&fixture);
    let account_a = gaia("gaia_a");
    let account_b = gaia("gaia_b");
    let accounts = BTreeSet::from([account_a.clone(), account_b.clone()]);
    assert!(panics(|| {
        accessor.set_multiple_accounts_time_pref(
            &accounts,
            keys::ACCOUNT_SWITCHING_PROMO_SUPPRESSED_BY_SWITCH,
            base_time_now(),
        );
    }));
    assert!(panics(|| {
        accessor.get_multiple_accounts_time_pref(
            &accounts,
            keys::ACCOUNT_SWITCHING_PROMO_SUPPRESSED_BY_SWITCH,
        );
    }));
}
