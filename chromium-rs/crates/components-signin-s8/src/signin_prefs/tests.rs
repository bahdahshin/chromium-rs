// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use components_prefs_s1::pref_store::PrefStore;
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s1::ValueType;
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::scoped_user_pref_update::ScopedListPrefUpdate;
use components_prefs_s2::value_conv::time_to_value;
use components_signin_s1::gaia_id_hash::GaiaIdHash;
use components_signin_s4::signin_prefs_keys as keys;
use components_signin_s7::signin_prefs_accessor::SigninPrefsAccessor;
use components_signin_s7::signin_prefs_registry::{PassKey, PrefDescriptor, SigninPrefsRegistry};
use crypto_s1::reference::ReferencePrimitives;
use google_apis_gaia_s1::gaia_id::GaiaId;

use super::*;
use crate::test_support::{
    make_signin_service, make_signin_service_with_recommended, MemoryPrefStore,
    SIGNIN_ACCOUNT_PREFS,
};

fn gaia(text: &str) -> GaiaId {
    GaiaId::new(text.to_string())
}

/// `signin::GaiaIdHash::FromGaiaId`.
fn hash_of(text: &str) -> GaiaIdHash {
    GaiaIdHash::from_gaia_id(&ReferencePrimitives, &gaia(text))
}

/// `base::DictValue::EnsureDict`: the dictionary at `key`, created if it is
/// missing or is not a dictionary.
fn ensure_dict<'a>(root: &'a mut Dict, key: &str) -> &'a mut Dict {
    let entry = root
        .entry(key.to_string())
        .or_insert_with(|| Value::Dict(Dict::new()));
    if !matches!(entry, Value::Dict(_)) {
        *entry = Value::Dict(Dict::new());
    }
    let Value::Dict(dict) = entry else {
        unreachable!("the entry was made a dictionary above");
    };
    dict
}

/// `SigninPrefsTest`: a service with the profile prefs registered, and a
/// registrar that observes it.
struct Fixture {
    service: Rc<PrefService>,
    store: Rc<MemoryPrefStore>,
    registrar: PrefChangeRegistrar,
}

impl Fixture {
    fn new() -> Self {
        let (service, store) = make_signin_service();
        let registrar = PrefChangeRegistrar::default();
        registrar.init(&service);
        Self {
            service,
            store,
            registrar,
        }
    }

    fn prefs(&self) -> SigninPrefs<'_> {
        SigninPrefs::new(&self.service)
    }

    fn has_account_prefs(&self, gaia_id: &GaiaId) -> bool {
        self.prefs().has_account_prefs(gaia_id)
    }

    /// `ScopedDictPrefUpdate` on the single-account dictionary, the test's
    /// direct write to the pref.
    fn edit_account_dict(&self, edit: impl FnOnce(&mut Dict)) {
        ScopedDictPrefUpdate::new(&self.service, "signin.accounts_metadata_dict")
            .get(|root| edit(root));
    }

    /// The single-account dictionary, as the tests look at it.
    fn account_prefs_dict(&self) -> Dict {
        match self.service.get_value("signin.accounts_metadata_dict") {
            Value::Dict(dict) => dict,
            _ => Dict::new(),
        }
    }

    /// The multi-account list, as the tests look at it.
    fn multiple_accounts_list(&self) -> List {
        match self
            .service
            .get_value("signin.multiple_accounts_metadata_list")
        {
            Value::List(list) => list,
            _ => List::new(),
        }
    }

    /// `ScopedListPrefUpdate` on the multi-account list, the test's direct write.
    fn edit_multiple_accounts(&self, edit: impl FnOnce(&mut List)) {
        ScopedListPrefUpdate::new(&self.service, "signin.multiple_accounts_metadata_list")
            .get(|list| edit(list));
    }
}

#[test]
fn account_prefs_initialization() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id");

    assert!(!fixture.has_account_prefs(&gaia_id));
    // Reading a value from a pref dict that does not exist yet returns a
    // default value and does not create the pref dict entry.
    assert_eq!(
        prefs.get_chrome_signin_interception_dismiss_count(&gaia_id),
        0
    );
    assert!(!fixture.has_account_prefs(&gaia_id));

    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id);
    assert!(fixture.has_account_prefs(&gaia_id));
    assert_eq!(
        prefs.get_chrome_signin_interception_dismiss_count(&gaia_id),
        1
    );
}

#[test]
fn removing_account_prefs() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id1 = gaia("gaia_id1");
    let gaia_id2 = gaia("gaia_id2");
    let gaia_id3 = gaia("gaia_id3");

    // Setting any value should create the dict entry for the given gaia id.
    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id1);
    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id2);
    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id3);
    assert!(fixture.has_account_prefs(&gaia_id1));
    assert!(fixture.has_account_prefs(&gaia_id2));
    assert!(fixture.has_account_prefs(&gaia_id3));

    // Should remove `gaia_id3`.
    assert_eq!(
        prefs
            .remove_all_account_prefs_except(&BTreeSet::from([gaia_id1.clone(), gaia_id2.clone()])),
        1
    );
    assert!(fixture.has_account_prefs(&gaia_id1));
    assert!(fixture.has_account_prefs(&gaia_id2));
    assert!(!fixture.has_account_prefs(&gaia_id3));

    // Should remove `gaia_id2`. Adding a non existing pref should have no effect
    // (`gaia_id3`).
    assert_eq!(
        prefs
            .remove_all_account_prefs_except(&BTreeSet::from([gaia_id1.clone(), gaia_id3.clone()])),
        1
    );
    assert!(fixture.has_account_prefs(&gaia_id1));
    assert!(!fixture.has_account_prefs(&gaia_id2));
    assert!(!fixture.has_account_prefs(&gaia_id3));
}

#[test]
fn removing_all_account_prefs() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id1 = gaia("gaia_id1");
    let gaia_id2 = gaia("gaia_id2");
    let gaia_id3 = gaia("gaia_id3");

    // Setting any value should create the dict entry for the given gaia id.
    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id1);
    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id2);
    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id3);
    assert!(fixture.has_account_prefs(&gaia_id1));
    assert!(fixture.has_account_prefs(&gaia_id2));
    assert!(fixture.has_account_prefs(&gaia_id3));

    // Passing no accounts in the arguments should clear all prefs.
    assert_eq!(prefs.remove_all_account_prefs_except(&BTreeSet::new()), 3);
    assert!(!fixture.has_account_prefs(&gaia_id1));
    assert!(!fixture.has_account_prefs(&gaia_id2));
    assert!(!fixture.has_account_prefs(&gaia_id3));
}

/// A closure that counts its calls.
fn counting_callback() -> (Rc<Cell<usize>>, Rc<dyn Fn()>) {
    let calls = Rc::new(Cell::new(0));
    let counter = Rc::clone(&calls);
    (calls, Rc::new(move || counter.set(counter.get() + 1)))
}

#[test]
fn observing_signin_pref_changes() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id1 = gaia("gaia_id1");
    let (calls, callback) = counting_callback();
    SigninPrefs::observe_signin_prefs_changes(&fixture.registrar, callback);

    assert!(!fixture.has_account_prefs(&gaia_id1));
    prefs.set_chrome_signin_interception_user_choice(&gaia_id1, ChromeSigninUserChoice::Signin);
    assert_eq!(calls.get(), 1);
    calls.set(0);

    // Creating a new pref in an existing dictionary should update.
    assert!(fixture.has_account_prefs(&gaia_id1));
    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id1);
    assert_eq!(calls.get(), 1);
    calls.set(0);

    // Doing any pref change should call an update, even on a different id.
    let gaia_id2 = gaia("gaia_id2");
    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id2);
    assert_eq!(calls.get(), 1);
    calls.set(0);

    // Changing an existing pref should update.
    let current_value = prefs.get_chrome_signin_interception_user_choice(&gaia_id1);
    let new_value = ChromeSigninUserChoice::DoNotSignin;
    assert_ne!(current_value, new_value);
    prefs.set_chrome_signin_interception_user_choice(&gaia_id1, new_value);
    assert_eq!(calls.get(), 1);
    calls.set(0);

    // Re-setting the same value should not notify.
    assert_eq!(
        new_value,
        prefs.get_chrome_signin_interception_user_choice(&gaia_id1)
    );
    prefs.set_chrome_signin_interception_user_choice(&gaia_id1, new_value);
    assert_eq!(calls.get(), 0);
}

#[test]
fn chrome_signin_interception_dismiss_count() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id");

    assert!(!fixture.has_account_prefs(&gaia_id));
    assert_eq!(
        prefs.get_chrome_signin_interception_dismiss_count(&gaia_id),
        0
    );

    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id);
    assert!(fixture.has_account_prefs(&gaia_id));
    assert_eq!(
        prefs.get_chrome_signin_interception_dismiss_count(&gaia_id),
        1
    );

    // Creating the main dict through setting a different pref should still return
    // the default value - 0.
    let gaia_id2 = gaia("gaia_id2");
    prefs.set_chrome_signin_interception_user_choice(&gaia_id2, ChromeSigninUserChoice::Signin);
    assert!(fixture.has_account_prefs(&gaia_id2));
    assert_eq!(
        prefs.get_chrome_signin_interception_dismiss_count(&gaia_id2),
        0
    );
}

#[test]
fn chrome_signin_interception_user_choice() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id");

    assert!(!fixture.has_account_prefs(&gaia_id));
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&gaia_id),
        ChromeSigninUserChoice::NoChoice
    );

    let new_value = ChromeSigninUserChoice::DoNotSignin;
    prefs.set_chrome_signin_interception_user_choice(&gaia_id, new_value);
    assert!(fixture.has_account_prefs(&gaia_id));
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&gaia_id),
        new_value
    );

    // Creating the main dict through setting a different pref should still return
    // the default value - ChromeSigninUserChoice::NoChoice.
    let gaia_id2 = gaia("gaia_id2");
    prefs.increment_chrome_signin_interception_dismiss_count(&gaia_id2);
    assert!(fixture.has_account_prefs(&gaia_id2));
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&gaia_id2),
        ChromeSigninUserChoice::NoChoice
    );
}

#[test]
fn chrome_last_signin_time() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id");

    assert!(!fixture.has_account_prefs(&gaia_id));
    assert_eq!(prefs.get_chrome_last_signin_time(&gaia_id), None);

    prefs.clear_all_chrome_last_signin_time();
    assert!(!fixture.has_account_prefs(&gaia_id));

    let last_signin_time = base_time_now();
    prefs.set_chrome_last_signin_time(&gaia_id, last_signin_time);
    assert!(fixture.has_account_prefs(&gaia_id));
    assert_eq!(
        prefs.get_chrome_last_signin_time(&gaia_id),
        Some(last_signin_time)
    );

    // Creating the main dict through setting a different pref should still return
    // the default value - no time.
    let gaia_id2 = gaia("gaia_id2");
    prefs.set_chrome_signin_interception_user_choice(&gaia_id2, ChromeSigninUserChoice::Signin);
    assert!(fixture.has_account_prefs(&gaia_id2));
    assert_eq!(prefs.get_chrome_last_signin_time(&gaia_id2), None);

    prefs.set_chrome_last_signin_time(&gaia_id2, last_signin_time);
    prefs.clear_all_chrome_last_signin_time();
    assert_eq!(prefs.get_chrome_last_signin_time(&gaia_id), None);
    assert_eq!(prefs.get_chrome_last_signin_time(&gaia_id2), None);
}

#[test]
fn chrome_signin_interception_last_bubble_decline_time() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id");

    assert!(!fixture.has_account_prefs(&gaia_id));
    assert_eq!(
        prefs.get_chrome_signin_interception_last_bubble_decline_time(&gaia_id),
        None
    );

    let last_reprompt_time = base_time_now();
    prefs.set_chrome_signin_interception_last_bubble_decline_time(&gaia_id, last_reprompt_time);
    assert!(fixture.has_account_prefs(&gaia_id));
    assert_eq!(
        prefs.get_chrome_signin_interception_last_bubble_decline_time(&gaia_id),
        Some(last_reprompt_time)
    );

    prefs.clear_chrome_signin_interception_last_bubble_decline_time(&gaia_id);
    assert_eq!(
        prefs.get_chrome_signin_interception_last_bubble_decline_time(&gaia_id),
        None
    );
    assert!(fixture.has_account_prefs(&gaia_id));

    // Creating the main dict through setting a different pref should still return
    // the default value - no time.
    let gaia_id2 = gaia("gaia_id2");
    prefs.set_chrome_signin_interception_user_choice(&gaia_id2, ChromeSigninUserChoice::Signin);
    assert!(fixture.has_account_prefs(&gaia_id2));
    assert_eq!(
        prefs.get_chrome_signin_interception_last_bubble_decline_time(&gaia_id2),
        None
    );
}

#[test]
fn chrome_signin_interception_reprompt_count() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id");

    assert!(!fixture.has_account_prefs(&gaia_id));
    assert_eq!(prefs.get_chrome_signin_bubble_reprompt_count(&gaia_id), 0);

    prefs.increment_chrome_signin_bubble_reprompt_count(&gaia_id);
    assert!(fixture.has_account_prefs(&gaia_id));
    assert_eq!(prefs.get_chrome_signin_bubble_reprompt_count(&gaia_id), 1);

    prefs.clear_chrome_signin_bubble_reprompt_count(&gaia_id);
    assert_eq!(prefs.get_chrome_signin_bubble_reprompt_count(&gaia_id), 0);

    // Creating the main dict through setting a different pref should still return
    // the default value - 0.
    let gaia_id2 = gaia("gaia_id2");
    prefs.set_chrome_signin_interception_user_choice(&gaia_id2, ChromeSigninUserChoice::Signin);
    assert!(fixture.has_account_prefs(&gaia_id2));
    assert_eq!(prefs.get_chrome_signin_bubble_reprompt_count(&gaia_id2), 0);
}

#[test]
fn bookmark_batch_upload_promo() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id_1 = gaia("gaia_id_1");

    let (count, last_time) =
        prefs.get_bookmark_batch_upload_promo_dismiss_count_with_last_time(&gaia_id_1);
    assert_eq!(count, 0);
    assert_eq!(last_time, None);

    let reference = base_time_now();
    prefs.increment_bookmark_batch_upload_promo_dismiss_count_with_last_time(&gaia_id_1);
    let (count, last_time) =
        prefs.get_bookmark_batch_upload_promo_dismiss_count_with_last_time(&gaia_id_1);
    assert_eq!(count, 1);
    let last_time = last_time.expect("the last dismiss time is set");
    assert!(last_time > reference);

    let gaia_id_2 = gaia("gaia_id_2");
    let (count, last_time) =
        prefs.get_bookmark_batch_upload_promo_dismiss_count_with_last_time(&gaia_id_2);
    assert_eq!(count, 0);
    assert_eq!(last_time, None);

    let reference2 = base_time_now();
    prefs.increment_bookmark_batch_upload_promo_dismiss_count_with_last_time(&gaia_id_2);
    let (count, last_time) =
        prefs.get_bookmark_batch_upload_promo_dismiss_count_with_last_time(&gaia_id_2);
    assert_eq!(count, 1);
    let last_time = last_time.expect("the last dismiss time is set");
    assert!(last_time > reference2);
}

#[test]
fn batch_upload_last_upload_remaining_local_data_count() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id_1 = gaia("gaia_id_1");
    let gaia_id_2 = gaia("gaia_id_2");
    assert_eq!(
        prefs.get_batch_upload_last_upload_remaining_local_data_count(&gaia_id_1),
        None
    );
    assert_eq!(
        prefs.get_batch_upload_last_upload_remaining_local_data_count(&gaia_id_2),
        None
    );
    prefs.set_batch_upload_last_upload_remaining_local_data_count(&gaia_id_1, 3);
    assert_eq!(
        prefs.get_batch_upload_last_upload_remaining_local_data_count(&gaia_id_1),
        Some(3)
    );
    assert_eq!(
        prefs.get_batch_upload_last_upload_remaining_local_data_count(&gaia_id_2),
        None
    );
    prefs.set_batch_upload_last_upload_remaining_local_data_count(&gaia_id_1, 0);
    assert_eq!(
        prefs.get_batch_upload_last_upload_remaining_local_data_count(&gaia_id_1),
        Some(0)
    );
}

#[test]
fn account_switching_tag() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id");
    assert_eq!(
        prefs.get_account_switching_tag(&gaia_id),
        AccountSwitchingTag::None
    );
    assert_eq!(prefs.get_account_switching_time(&gaia_id), None);
    let switch_time = base_time_now();
    prefs.set_account_switching_tag(&gaia_id, AccountSwitchingTag::SwitchedTo, switch_time);
    assert_eq!(
        prefs.get_account_switching_tag(&gaia_id),
        AccountSwitchingTag::SwitchedTo
    );
    assert_eq!(
        prefs.get_account_switching_time(&gaia_id),
        Some(switch_time)
    );

    // An out-of-range persisted value is treated as `None`.
    fixture.edit_account_dict(|root| {
        ensure_dict(root, "invalid").insert(keys::ACCOUNT_SWITCHING_TAG.to_string(), Value::Int(7));
    });
    assert_eq!(
        prefs.get_account_switching_tag(&gaia("invalid")),
        AccountSwitchingTag::None
    );
}

#[test]
#[should_panic(expected = "must not be None")]
fn account_switching_tag_none_panics() {
    let fixture = Fixture::new();
    fixture.prefs().set_account_switching_tag(
        &gaia("gaia_id"),
        AccountSwitchingTag::None,
        base_time_now(),
    );
}

#[test]
#[should_panic(expected = "must not be null")]
fn account_switching_tag_null_time_panics() {
    let fixture = Fixture::new();
    fixture.prefs().set_account_switching_tag(
        &gaia("gaia_id"),
        AccountSwitchingTag::SwitchedTo,
        Time::default(),
    );
}

#[test]
fn account_switching_source_account_hash() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let target_gaia_id = gaia("target_gaia_id");
    let other_target_gaia_id = gaia("other_target_gaia_id");
    let source_hash = hash_of("source_gaia_id");
    let other_hash = hash_of("other_gaia_id");
    let switch_time = base_time_now();

    // Invalid hash returns `None`.
    assert_eq!(
        prefs.find_account_switched_from(&GaiaIdHash::from_binary(Vec::new())),
        None
    );

    // Corrupted or incomplete entries carrying the hash are ignored: empty key,
    // non-dict entry, untagged entry, and invalid tag.
    let source_hash_text = source_hash.to_base64();
    fixture.edit_account_dict(|root| {
        {
            let empty_key = ensure_dict(root, "");
            empty_key.insert(
                keys::ACCOUNT_SWITCHING_TAG.to_string(),
                Value::Int(AccountSwitchingTag::SwitchedTo as i32),
            );
            empty_key.insert(
                keys::ACCOUNT_SWITCHING_SOURCE_ACCOUNT_HASH.to_string(),
                Value::String(source_hash_text.clone()),
            );
        }
        root.insert(
            "not_a_dict".to_string(),
            Value::String("corrupted".to_string()),
        );
        {
            let untagged = ensure_dict(root, "untagged");
            untagged.insert(
                keys::ACCOUNT_SWITCHING_SOURCE_ACCOUNT_HASH.to_string(),
                Value::String(source_hash_text.clone()),
            );
            untagged.insert(
                keys::ACCOUNT_SWITCHING_TIME.to_string(),
                time_to_value(switch_time),
            );
        }
        {
            let invalid_tag = ensure_dict(root, "invalid_tag");
            invalid_tag.insert(keys::ACCOUNT_SWITCHING_TAG.to_string(), Value::Int(7));
            invalid_tag.insert(
                keys::ACCOUNT_SWITCHING_TIME.to_string(),
                time_to_value(switch_time),
            );
            invalid_tag.insert(
                keys::ACCOUNT_SWITCHING_SOURCE_ACCOUNT_HASH.to_string(),
                Value::String(source_hash_text.clone()),
            );
        }
    });
    assert_eq!(prefs.find_account_switched_from(&source_hash), None);

    prefs.set_account_switching_tag(
        &other_target_gaia_id,
        AccountSwitchingTag::SwitchedTo,
        switch_time,
    );
    prefs.set_account_switching_source_account_hash(&other_target_gaia_id, &other_hash);
    assert_eq!(prefs.find_account_switched_from(&source_hash), None);
    assert_eq!(
        prefs.find_account_switched_from(&other_hash),
        Some(other_target_gaia_id.clone())
    );

    prefs.set_account_switching_tag(
        &target_gaia_id,
        AccountSwitchingTag::SwitchedTo,
        switch_time,
    );
    prefs.set_account_switching_source_account_hash(&target_gaia_id, &source_hash);
    assert_eq!(
        prefs.find_account_switched_from(&source_hash),
        Some(target_gaia_id)
    );
    assert_eq!(
        prefs.find_account_switched_from(&other_hash),
        Some(other_target_gaia_id)
    );
    assert_eq!(
        prefs.find_account_switched_from(&GaiaIdHash::from_binary(Vec::new())),
        None
    );
}

#[test]
fn clear_all_account_switching_tags() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id_1 = gaia("gaia_id_1");
    let gaia_id_2 = gaia("gaia_id_2");
    let source_hash = hash_of("source_gaia_id");
    let switch_time = base_time_now();

    prefs.set_chrome_signin_interception_user_choice(&gaia_id_1, ChromeSigninUserChoice::Signin);
    prefs.set_account_switching_tag(&gaia_id_1, AccountSwitchingTag::SwitchedBack, switch_time);
    prefs.set_account_switching_tag(&gaia_id_2, AccountSwitchingTag::SwitchedTo, switch_time);
    prefs.set_account_switching_source_account_hash(&gaia_id_2, &source_hash);
    assert_eq!(
        prefs.find_account_switched_from(&source_hash),
        Some(gaia_id_2.clone())
    );

    prefs.clear_all_account_switching_tags();
    for gaia_id in [&gaia_id_1, &gaia_id_2] {
        assert_eq!(
            prefs.get_account_switching_tag(gaia_id),
            AccountSwitchingTag::None
        );
        assert_eq!(prefs.get_account_switching_time(gaia_id), None);
    }
    assert_eq!(prefs.find_account_switched_from(&source_hash), None);
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&gaia_id_1),
        ChromeSigninUserChoice::Signin
    );

    // Clearing again writes nothing.
    let (calls, callback) = counting_callback();
    SigninPrefs::observe_signin_prefs_changes(&fixture.registrar, callback);
    prefs.clear_all_account_switching_tags();
    assert_eq!(calls.get(), 0);
}

#[test]
fn remove_all_account_prefs_prunes_account_switching_source_hash() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id_1 = gaia("gaia_id_1");
    let gaia_id_2 = gaia("gaia_id_2");
    let source_hash = hash_of("source_gaia_id");
    let switch_time = base_time_now();

    prefs.set_account_switching_tag(&gaia_id_1, AccountSwitchingTag::SwitchedTo, switch_time);
    prefs.set_account_switching_source_account_hash(&gaia_id_1, &source_hash);
    prefs.set_account_switching_tag(&gaia_id_2, AccountSwitchingTag::SwitchedBack, switch_time);

    // Kept while `gaia_id_1` remains.
    assert_eq!(
        prefs.remove_all_account_prefs_except(&BTreeSet::from([gaia_id_1.clone()])),
        1
    );
    assert_eq!(
        prefs.find_account_switched_from(&source_hash),
        Some(gaia_id_1)
    );
    // Automatically pruned when `gaia_id_1` is removed.
    assert_eq!(prefs.remove_all_account_prefs_except(&BTreeSet::new()), 1);
    assert_eq!(prefs.find_account_switched_from(&source_hash), None);
}

#[test]
fn google_web_active_days_prefs() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id_1 = gaia("gaia_id_1");
    let gaia_id_2 = gaia("gaia_id_2");
    let day_1 = Time::from_time_t(1_700_000_000);
    let day_2 = day_1 + TimeDelta::from_days(3);

    // Defaults to 0 / None without creating account dicts.
    assert_eq!(prefs.get_google_web_active_days_bitmask(&gaia_id_1), 0);
    assert_eq!(prefs.get_google_web_last_active_day(&gaia_id_1), None);
    assert!(!fixture.has_account_prefs(&gaia_id_1));

    // Round-trip persistence isolated per GaiaId.
    prefs.set_google_web_active_days(&gaia_id_1, 0b1011, day_1);
    assert!(fixture.has_account_prefs(&gaia_id_1));
    assert_eq!(prefs.get_google_web_active_days_bitmask(&gaia_id_1), 0b1011);
    assert_eq!(
        prefs.get_google_web_last_active_day(&gaia_id_1),
        Some(day_1)
    );
    assert_eq!(prefs.get_google_web_active_days_bitmask(&gaia_id_2), 0);
    assert_eq!(prefs.get_google_web_last_active_day(&gaia_id_2), None);
    prefs.set_google_web_active_days(&gaia_id_2, 0b11001, day_2);
    assert_eq!(prefs.get_google_web_active_days_bitmask(&gaia_id_1), 0b1011);
    assert_eq!(
        prefs.get_google_web_last_active_day(&gaia_id_1),
        Some(day_1)
    );
    assert_eq!(
        prefs.get_google_web_active_days_bitmask(&gaia_id_2),
        0b11001
    );
    assert_eq!(
        prefs.get_google_web_last_active_day(&gaia_id_2),
        Some(day_2)
    );

    // Overwriting existing values persists the updated state.
    prefs.set_google_web_active_days(&gaia_id_1, 0b101101, day_2);
    assert_eq!(
        prefs.get_google_web_active_days_bitmask(&gaia_id_1),
        0b101101
    );
    assert_eq!(
        prefs.get_google_web_last_active_day(&gaia_id_1),
        Some(day_2)
    );

    // Removing an account via `remove_all_account_prefs_except` prunes its Google
    // web active-day prefs while preserving kept accounts.
    assert_eq!(
        prefs.remove_all_account_prefs_except(&BTreeSet::from([gaia_id_2.clone()])),
        1
    );
    assert!(!fixture.has_account_prefs(&gaia_id_1));
    assert_eq!(prefs.get_google_web_active_days_bitmask(&gaia_id_1), 0);
    assert_eq!(prefs.get_google_web_last_active_day(&gaia_id_1), None);
    assert!(fixture.has_account_prefs(&gaia_id_2));
    assert_eq!(
        prefs.get_google_web_active_days_bitmask(&gaia_id_2),
        0b11001
    );
    assert_eq!(
        prefs.get_google_web_last_active_day(&gaia_id_2),
        Some(day_2)
    );
}

#[test]
fn deprecating_prefs_in_account_dict() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id_1");

    // Increment a random valid pref.
    prefs.increment_chrome_signin_bubble_reprompt_count(&gaia_id);
    assert!(fixture.has_account_prefs(&gaia_id));
    assert_eq!(prefs.get_chrome_signin_bubble_reprompt_count(&gaia_id), 1);
    assert_eq!(prefs.get_deprecated_pref_for_testing(&gaia_id), None);
    prefs.set_deprecated_pref_for_testing(&gaia_id);
    assert!(prefs.get_deprecated_pref_for_testing(&gaia_id).is_some());

    // This should clear the deprecated prefs and keep the valid pref.
    prefs.migrate_obsolete_signin_prefs();
    assert_eq!(prefs.get_chrome_signin_bubble_reprompt_count(&gaia_id), 1);
    assert_eq!(prefs.get_deprecated_pref_for_testing(&gaia_id), None);
}

#[test]
fn bookmark_manager_signin_promo_counts() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id_1 = gaia("gaia_id_1");
    let gaia_id_2 = gaia("gaia_id_2");

    assert_eq!(
        prefs.get_bookmark_manager_signin_promo_impression_count(&gaia_id_1),
        0
    );
    assert_eq!(
        prefs.get_bookmark_manager_signin_promo_dismiss_count(&gaia_id_1),
        0
    );
    prefs.increment_bookmark_manager_signin_promo_impression_count(&gaia_id_1);
    prefs.increment_bookmark_manager_signin_promo_impression_count(&gaia_id_1);
    prefs.increment_bookmark_manager_signin_promo_dismiss_count(&gaia_id_1);
    assert_eq!(
        prefs.get_bookmark_manager_signin_promo_impression_count(&gaia_id_1),
        2
    );
    assert_eq!(
        prefs.get_bookmark_manager_signin_promo_dismiss_count(&gaia_id_1),
        1
    );
    assert_eq!(
        prefs.get_bookmark_manager_signin_promo_impression_count(&gaia_id_2),
        0
    );
    assert_eq!(
        prefs.get_bookmark_manager_signin_promo_dismiss_count(&gaia_id_2),
        0
    );
}

/// The dictionary at `key` of `dict`, if it is one.
fn dict_at<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    dict.get(key)?.as_dict()
}

/// `dict[gaia]["CrossDevicePromoPrefs"]["history"]`, created if missing.
fn cross_device_history<'a>(root: &'a mut Dict, gaia_id: &str) -> &'a mut Dict {
    ensure_dict(
        ensure_dict(ensure_dict(root, gaia_id), "CrossDevicePromoPrefs"),
        "history",
    )
}

#[test]
fn avatar_button_promo_counts() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id_1");

    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        0
    );
    prefs.increment_avatar_button_history_sync_promo_shown_count(&gaia_id);
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_used_count(&gaia_id),
        0
    );
    prefs.increment_avatar_button_history_sync_promo_used_count(&gaia_id);
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_used_count(&gaia_id),
        1
    );

    assert_eq!(
        prefs.get_avatar_button_batch_upload_promo_shown_count(&gaia_id),
        0
    );
    prefs.increment_avatar_button_batch_upload_promo_shown_count(&gaia_id);
    assert_eq!(
        prefs.get_avatar_button_batch_upload_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_promo_used_count(&gaia_id),
        0
    );
    prefs.increment_avatar_button_batch_upload_promo_used_count(&gaia_id);
    assert_eq!(
        prefs.get_avatar_button_batch_upload_promo_used_count(&gaia_id),
        1
    );

    assert_eq!(
        prefs.get_avatar_button_batch_upload_bookmark_promo_shown_count(&gaia_id),
        0
    );
    prefs.increment_avatar_button_batch_upload_bookmark_promo_shown_count(&gaia_id);
    assert_eq!(
        prefs.get_avatar_button_batch_upload_bookmark_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_bookmark_promo_used_count(&gaia_id),
        0
    );
    prefs.increment_avatar_button_batch_upload_bookmark_promo_used_count(&gaia_id);
    assert_eq!(
        prefs.get_avatar_button_batch_upload_bookmark_promo_used_count(&gaia_id),
        1
    );

    assert_eq!(
        prefs.get_avatar_button_batch_upload_windows10_depreciation_promo_shown_count(&gaia_id),
        0
    );
    prefs.increment_avatar_button_batch_upload_windows10_depreciation_promo_shown_count(&gaia_id);
    assert_eq!(
        prefs.get_avatar_button_batch_upload_windows10_depreciation_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_windows10_depreciation_promo_used_count(&gaia_id),
        0
    );
    prefs.increment_avatar_button_batch_upload_windows10_depreciation_promo_used_count(&gaia_id);
    assert_eq!(
        prefs.get_avatar_button_batch_upload_windows10_depreciation_promo_used_count(&gaia_id),
        1
    );

    assert_eq!(
        prefs.get_avatar_button_signin_promo_shown_count(&gaia_id),
        0
    );
    assert_eq!(
        prefs.get_avatar_button_signin_promo_last_shown_time(&gaia_id),
        None
    );
    let now = base_time_now();
    prefs.increment_avatar_button_signin_promo_shown_count(&gaia_id);
    prefs.set_avatar_button_signin_promo_last_shown_time(&gaia_id, now);
    assert_eq!(
        prefs.get_avatar_button_signin_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_signin_promo_last_shown_time(&gaia_id),
        Some(now)
    );
    assert_eq!(prefs.get_avatar_button_signin_promo_used_count(&gaia_id), 0);
    prefs.increment_avatar_button_signin_promo_used_count(&gaia_id);
    assert_eq!(prefs.get_avatar_button_signin_promo_used_count(&gaia_id), 1);
}

#[test]
fn cross_device_promo_state() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id_1");
    let now = base_time_now();

    type State = CrossDevicePromoState;
    // Each surface is stored independently under its own sub-dictionary.
    let test_cases: [(CrossDevicePromoSurface, &str, State); 5] = [
        (
            CrossDevicePromoSurface::History,
            "history",
            State {
                shown_count: 1,
                ..State::default()
            },
        ),
        (
            CrossDevicePromoSurface::BookmarkSave,
            "bookmark_save",
            State {
                shown_count: 2,
                dismissed_count: 1,
                last_dismissed_time: Some(now),
            },
        ),
        (
            CrossDevicePromoSurface::PasswordSave,
            "password_save",
            State {
                shown_count: 3,
                ..State::default()
            },
        ),
        (
            CrossDevicePromoSurface::AddressSave,
            "address_save",
            State {
                dismissed_count: 2,
                ..State::default()
            },
        ),
        (
            CrossDevicePromoSurface::PaymentSave,
            "payment_save",
            State {
                shown_count: 5,
                dismissed_count: 0,
                last_dismissed_time: Some(now),
            },
        ),
    ];

    for (test_surface, _, _) in &test_cases {
        assert_eq!(
            prefs.get_cross_device_promo_state(&gaia_id, *test_surface),
            State::default()
        );
    }
    for (test_surface, _, state) in &test_cases {
        prefs.set_cross_device_promo_state(&gaia_id, *test_surface, state);
    }

    let root = fixture.account_prefs_dict();
    let raw_cross_device_dict = dict_at(
        dict_at(&root, gaia_id.as_str()).expect("account dict"),
        "CrossDevicePromoPrefs",
    )
    .expect("cross-device dict");
    for (test_surface, dict_key, state) in &test_cases {
        assert_eq!(
            prefs.get_cross_device_promo_state(&gaia_id, *test_surface),
            *state,
            "surface {dict_key}"
        );
        let mut expected_dict = Dict::new();
        expected_dict.insert("shown_count".to_string(), Value::Int(state.shown_count));
        expected_dict.insert(
            "dismissed_count".to_string(),
            Value::Int(state.dismissed_count),
        );
        if let Some(last_dismissed_time) = state.last_dismissed_time {
            expected_dict.insert(
                "last_dismissed_time".to_string(),
                time_to_value(last_dismissed_time),
            );
        }
        let raw_dict = dict_at(raw_cross_device_dict, dict_key).expect("surface dict");
        assert_eq!(raw_dict, &expected_dict, "surface {dict_key}");
    }

    // Writing a state without `last_dismissed_time` clears it.
    prefs.set_cross_device_promo_state(
        &gaia_id,
        CrossDevicePromoSurface::BookmarkSave,
        &State {
            shown_count: 2,
            ..State::default()
        },
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, CrossDevicePromoSurface::BookmarkSave),
        State {
            shown_count: 2,
            ..State::default()
        }
    );
}

// `CrossDevicePromoPrefs.history.shown_after_dismissal` was replaced by
// `dismissed_count`: users who reached the previous limit (shown once after a
// dismissal) stay capped, and a past dismissal still counts.
#[test]
fn migrate_cross_device_history_promo_shown_after_dismissal() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let capped_gaia_id = "capped_gaia_id";
    let dismissed_gaia_id = "dismissed_gaia_id";
    let shown_gaia_id = "shown_gaia_id";
    let migrated_gaia_id = "migrated_gaia_id";
    let time = Time::from_time_t(1_700_000_000);

    fixture.edit_account_dict(|root| {
        {
            let capped_history = cross_device_history(root, capped_gaia_id);
            capped_history.insert("shown_count".to_string(), Value::Int(2));
            capped_history.insert("last_dismissed_time".to_string(), time_to_value(time));
            capped_history.insert("shown_after_dismissal".to_string(), Value::Bool(true));
        }
        {
            let dismissed_history = cross_device_history(root, dismissed_gaia_id);
            dismissed_history.insert("shown_count".to_string(), Value::Int(1));
            dismissed_history.insert("last_dismissed_time".to_string(), time_to_value(time));
            dismissed_history.insert("shown_after_dismissal".to_string(), Value::Bool(false));
        }
        {
            let shown_history = cross_device_history(root, shown_gaia_id);
            shown_history.insert("shown_count".to_string(), Value::Int(3));
            shown_history.insert("shown_after_dismissal".to_string(), Value::Bool(false));
        }
        // Already migrated data with a higher count is left as is.
        {
            let migrated_history = cross_device_history(root, migrated_gaia_id);
            migrated_history.insert("dismissed_count".to_string(), Value::Int(3));
            migrated_history.insert("shown_after_dismissal".to_string(), Value::Bool(true));
        }
    });

    prefs.migrate_obsolete_signin_prefs();
    let history = CrossDevicePromoSurface::History;
    type State = CrossDevicePromoState;
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia(capped_gaia_id), history),
        State {
            shown_count: 2,
            dismissed_count: 2,
            last_dismissed_time: Some(time),
        }
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia(dismissed_gaia_id), history),
        State {
            shown_count: 1,
            dismissed_count: 1,
            last_dismissed_time: Some(time),
        }
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia(shown_gaia_id), history),
        State {
            shown_count: 3,
            ..State::default()
        }
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia(migrated_gaia_id), history),
        State {
            dismissed_count: 3,
            ..State::default()
        }
    );

    // The deprecated key is removed from all accounts.
    let root = fixture.account_prefs_dict();
    for gaia_id in [
        capped_gaia_id,
        dismissed_gaia_id,
        shown_gaia_id,
        migrated_gaia_id,
    ] {
        let raw_history = dict_at(
            dict_at(
                dict_at(&root, gaia_id).expect("account dict"),
                "CrossDevicePromoPrefs",
            )
            .expect("cross-device dict"),
            "history",
        )
        .expect("history dict");
        assert!(!raw_history.contains_key("shown_after_dismissal"));
    }
}

#[test]
fn empty_gaia_interception_user_choice() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let empty_gaia = GaiaId::default();
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&empty_gaia),
        ChromeSigninUserChoice::NoChoice
    );
    assert!(!fixture.has_account_prefs(&empty_gaia));
    prefs.set_chrome_signin_interception_user_choice(&empty_gaia, ChromeSigninUserChoice::Signin);
    assert!(!fixture.has_account_prefs(&empty_gaia));
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&empty_gaia),
        ChromeSigninUserChoice::NoChoice
    );
}

#[test]
fn migrate_obsolete_account_prefs_with_corrupted_entry() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let valid_gaia = gaia("valid_gaia");
    let other_valid_gaia = gaia("other_valid_gaia");
    prefs.set_deprecated_pref_for_testing(&valid_gaia);
    prefs.increment_chrome_signin_bubble_reprompt_count(&valid_gaia);
    prefs.set_chrome_signin_interception_user_choice(
        &other_valid_gaia,
        ChromeSigninUserChoice::Signin,
    );
    assert!(prefs.get_deprecated_pref_for_testing(&valid_gaia).is_some());

    // Corrupt the accounts dict by adding non-dict entries.
    fixture.edit_account_dict(|root| {
        root.insert(
            "corrupted_account_not_a_dict".to_string(),
            Value::String("corrupted_string_value".to_string()),
        );
        root.insert("corrupted_account_int".to_string(), Value::Int(12345));
    });
    assert_eq!(fixture.account_prefs_dict().len(), 4);

    // MigrateObsoleteSigninPrefs should not crash on non-dict entries, should
    // remove them, and should clean up deprecated prefs from valid accounts
    // while keeping their other keys intact.
    prefs.migrate_obsolete_signin_prefs();
    assert_eq!(prefs.get_deprecated_pref_for_testing(&valid_gaia), None);
    assert_eq!(
        prefs.get_chrome_signin_bubble_reprompt_count(&valid_gaia),
        1
    );
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&other_valid_gaia),
        ChromeSigninUserChoice::Signin
    );

    let mut expected_accounts = Dict::new();
    ensure_dict(&mut expected_accounts, valid_gaia.as_str()).insert(
        "ChromeSigninInterceptionRepromptCount".to_string(),
        Value::Int(1),
    );
    ensure_dict(&mut expected_accounts, other_valid_gaia.as_str()).insert(
        keys::CHROME_SIGNIN_INTERCEPTION_USER_CHOICE.to_string(),
        Value::Int(ChromeSigninUserChoice::Signin as i32),
    );
    assert_eq!(fixture.account_prefs_dict(), expected_accounts);
}

#[test]
fn promo_pref_reads_have_no_side_effects() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id_read_only");
    let (calls, callback) = counting_callback();
    SigninPrefs::observe_signin_prefs_changes(&fixture.registrar, callback);

    // Reading nested promo prefs for a non-existent account must not create an
    // account dictionary entry or notify pref observers.
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        0
    );
    assert_eq!(
        prefs.get_avatar_button_signin_promo_last_shown_time(&gaia_id),
        None
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, CrossDevicePromoSurface::History),
        CrossDevicePromoState::default()
    );
    assert!(!fixture.has_account_prefs(&gaia_id));
    assert_eq!(calls.get(), 0);

    // Each write operation notifies pref observers once and creates the account
    // entry.
    prefs.increment_avatar_button_history_sync_promo_shown_count(&gaia_id);
    assert!(fixture.has_account_prefs(&gaia_id));
    assert_eq!(calls.get(), 1);
    calls.set(0);

    // Subsequent reads on an existing account still do not notify.
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, CrossDevicePromoSurface::History),
        CrossDevicePromoState::default()
    );
    assert_eq!(calls.get(), 0);
}

#[test]
fn promo_count_increment_saturates_at_int_max() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id_saturation");
    fixture.edit_account_dict(|root| {
        ensure_dict(
            ensure_dict(root, gaia_id.as_str()),
            "AvatarButtonPromoCountDictionary",
        )
        .insert(
            "AvatarButtonHistorySyncPromoShownCount".to_string(),
            Value::Int(i32::MAX),
        );
    });
    prefs.increment_avatar_button_history_sync_promo_shown_count(&gaia_id);
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        i32::MAX
    );
}

/// Corrupted on-disk data: the accounts pref itself is not a dict. Reads must
/// return default values, clears must be a no-op, and the first write must
/// replace the corrupted value with a proper dict holding only the written
/// account.
#[test]
fn corrupted_accounts_pref_is_ignored_on_read_and_overwritten_on_write() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id_corrupted");
    let time = Time::from_time_t(1_700_000_000);
    // `SetUserPref` in C++ writes any value. The service would refuse a value of
    // another type than the registered one, so the value goes to the user store.
    fixture
        .store
        .set_value("signin.accounts_metadata_dict", Value::Int(42), 0);
    assert_eq!(
        fixture.store.get_value("signin.accounts_metadata_dict"),
        Some(Value::Int(42))
    );
    let history = CrossDevicePromoSurface::History;

    // Reads are ignored: every value kind falls back to its default.
    assert!(!fixture.has_account_prefs(&gaia_id));
    assert_eq!(prefs.get_chrome_signin_bubble_reprompt_count(&gaia_id), 0);
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        0
    );
    assert!(!prefs.get_extensions_explicit_browser_signin(&gaia_id));
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, history),
        CrossDevicePromoState::default()
    );
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&gaia_id),
        ChromeSigninUserChoice::NoChoice
    );

    // Clears are a no-op and leave the corrupted value untouched.
    prefs.clear_chrome_signin_bubble_reprompt_count(&gaia_id);
    assert_eq!(
        fixture.store.get_value("signin.accounts_metadata_dict"),
        Some(Value::Int(42))
    );

    // A top-level write replaces the corrupted value with a dict that contains
    // only the written account and key.
    assert_eq!(
        prefs.increment_chrome_signin_bubble_reprompt_count(&gaia_id),
        1
    );
    assert_eq!(prefs.get_chrome_signin_bubble_reprompt_count(&gaia_id), 1);
    assert!(fixture.has_account_prefs(&gaia_id));
    let mut expected_accounts = Dict::new();
    ensure_dict(&mut expected_accounts, gaia_id.as_str()).insert(
        "ChromeSigninInterceptionRepromptCount".to_string(),
        Value::Int(1),
    );
    assert_eq!(fixture.account_prefs_dict(), expected_accounts);

    // Nested writes then build on the now valid dict.
    prefs.increment_avatar_button_history_sync_promo_shown_count(&gaia_id);
    prefs.set_cross_device_promo_state(
        &gaia_id,
        history,
        &CrossDevicePromoState {
            last_dismissed_time: Some(time),
            ..CrossDevicePromoState::default()
        },
    );
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, history),
        CrossDevicePromoState {
            last_dismissed_time: Some(time),
            ..CrossDevicePromoState::default()
        }
    );
    let account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    ensure_dict(account, "AvatarButtonPromoCountDictionary").insert(
        "AvatarButtonHistorySyncPromoShownCount".to_string(),
        Value::Int(1),
    );
    let history_dict = ensure_dict(ensure_dict(account, "CrossDevicePromoPrefs"), "history");
    history_dict.insert("shown_count".to_string(), Value::Int(0));
    history_dict.insert("dismissed_count".to_string(), Value::Int(0));
    history_dict.insert("last_dismissed_time".to_string(), time_to_value(time));
    assert_eq!(fixture.account_prefs_dict(), expected_accounts);
}

/// A multi-account entry: `{"gaia_ids": [...], "prefs": {...}}`.
fn multi_account_entry(gaia_ids: &[&str], prefs: Option<Dict>) -> Value {
    let mut entry = Dict::new();
    entry.insert(
        "gaia_ids".to_string(),
        Value::List(
            gaia_ids
                .iter()
                .map(|id| Value::String(id.to_string()))
                .collect(),
        ),
    );
    if let Some(prefs) = prefs {
        entry.insert("prefs".to_string(), Value::Dict(prefs));
    }
    Value::Dict(entry)
}

/// The `gaia_ids` of entry `index` of the multi-account list.
fn gaia_ids_of(list: &List, index: usize) -> Vec<String> {
    list[index]
        .as_dict()
        .and_then(|entry| entry.get("gaia_ids"))
        .and_then(Value::as_list)
        .expect("a multi-account entry has gaia_ids")
        .iter()
        .map(|id| id.as_str().expect("a gaia id is a string").to_string())
        .collect()
}

/// Whether `f` panics. The C++ `EXPECT_CHECK_DEATH`.
fn panics(f: impl FnOnce()) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err()
}

#[test]
fn multiple_accounts_prefs_and_removal_cleanup() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let account_a = gaia("gaia_a");
    let account_b = gaia("gaia_b");
    let account_c = gaia("gaia_c");
    let account_d = gaia("gaia_d");

    assert_eq!(
        prefs.get_account_switching_promo_explicit_dismissal_count(&account_a, &account_b),
        0
    );
    assert!(!prefs.is_account_switching_promo_suppressed_by_switch(&account_a, &account_b));
    assert!(fixture.multiple_accounts_list().is_empty());

    prefs.set_chrome_last_signin_time(&account_a, base_time_now());
    assert_eq!(
        prefs.increment_account_switching_promo_explicit_dismissal_count(&account_b, &account_a),
        1
    );
    assert_eq!(
        prefs.increment_account_switching_promo_explicit_dismissal_count(&account_a, &account_b),
        2
    );
    prefs.set_account_switching_promo_suppressed_by_switch(&account_c, &account_a);
    prefs.set_account_switching_promo_suppressed_by_switch(&account_d, &account_c);

    assert_eq!(
        prefs.get_account_switching_promo_explicit_dismissal_count(&account_a, &account_b),
        2
    );
    assert_eq!(
        prefs.get_account_switching_promo_explicit_dismissal_count(&account_b, &account_a),
        2
    );
    assert!(!prefs.is_account_switching_promo_suppressed_by_switch(&account_a, &account_b));
    assert!(prefs.is_account_switching_promo_suppressed_by_switch(&account_a, &account_c));
    assert!(prefs.is_account_switching_promo_suppressed_by_switch(&account_c, &account_a));
    assert!(!fixture.has_account_prefs(&account_b));
    assert!(!fixture.has_account_prefs(&account_c));

    let list = fixture.multiple_accounts_list();
    assert_eq!(list.len(), 3);
    let first_entry = list[0].as_dict().expect("a dictionary entry");
    assert!(!first_entry.contains_key("primary_gaia_id"));
    assert!(!first_entry.contains_key("target_gaia_ids"));
    assert_eq!(gaia_ids_of(&list, 0), ["gaia_a", "gaia_b"]);

    let accessor = SigninPrefsAccessor::new(
        &fixture.service,
        SigninPrefsRegistry::create_pass_key_for_testing(),
    );
    let key = keys::ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT;
    assert_eq!(
        accessor.increment_multiple_accounts_int_pref(
            &BTreeSet::from([account_c.clone(), account_a.clone(), account_b.clone()]),
            key
        ),
        1
    );
    assert_eq!(
        accessor.increment_multiple_accounts_int_pref(
            &BTreeSet::from([account_b.clone(), account_c.clone(), account_a.clone()]),
            key
        ),
        2
    );
    assert_eq!(
        accessor.get_multiple_accounts_int_pref(
            &BTreeSet::from([account_a.clone(), account_b.clone(), account_c.clone()]),
            key
        ),
        2
    );
    let list = fixture.multiple_accounts_list();
    assert_eq!(list.len(), 4);
    assert_eq!(gaia_ids_of(&list, 3), ["gaia_a", "gaia_b", "gaia_c"]);

    fixture.edit_multiple_accounts(|list| {
        list.push(Value::String("malformed_entry".to_string()));
        list.push(multi_account_entry(&["gaia_a", "gaia_c"], None));
    });
    assert_eq!(fixture.multiple_accounts_list().len(), 6);

    let (calls, callback) = counting_callback();
    SigninPrefs::observe_signin_prefs_changes(&fixture.registrar, callback);
    assert_eq!(
        prefs.remove_all_account_prefs_except(&BTreeSet::from([
            account_a.clone(),
            account_c.clone(),
            account_d.clone()
        ])),
        0
    );
    assert_eq!(calls.get(), 1);
    calls.set(0);

    assert_eq!(
        prefs.get_account_switching_promo_explicit_dismissal_count(&account_a, &account_b),
        0
    );
    assert_eq!(fixture.multiple_accounts_list().len(), 2);
    assert!(fixture.has_account_prefs(&account_a));
    assert!(prefs.get_chrome_last_signin_time(&account_a).is_some());
    assert!(prefs.is_account_switching_promo_suppressed_by_switch(&account_a, &account_c));
    assert!(prefs.is_account_switching_promo_suppressed_by_switch(&account_c, &account_d));

    assert_eq!(
        prefs.remove_all_account_prefs_except(&BTreeSet::from([
            account_a.clone(),
            account_c.clone(),
            account_d.clone()
        ])),
        0
    );
    assert_eq!(calls.get(), 0);

    assert_eq!(
        prefs.remove_all_account_prefs_except(&BTreeSet::from([
            account_a.clone(),
            account_c.clone()
        ])),
        0
    );
    assert_eq!(calls.get(), 1);
    calls.set(0);
    assert!(!prefs.is_account_switching_promo_suppressed_by_switch(&account_c, &account_d));
    assert!(prefs.is_account_switching_promo_suppressed_by_switch(&account_a, &account_c));
    assert_eq!(fixture.multiple_accounts_list().len(), 1);

    assert_eq!(
        prefs.remove_all_account_prefs_except(&BTreeSet::from([account_c.clone()])),
        1
    );
    assert_eq!(calls.get(), 2);
    assert!(!fixture.has_account_prefs(&account_a));
    assert!(!prefs.is_account_switching_promo_suppressed_by_switch(&account_a, &account_c));
    assert!(fixture.multiple_accounts_list().is_empty());
}

#[test]
fn migrate_obsolete_multiple_accounts_prefs() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let account_a = gaia("gaia_a");
    let account_b = gaia("gaia_b");
    let suppressed = keys::ACCOUNT_SWITCHING_PROMO_SUPPRESSED_BY_SWITCH;
    prefs.set_account_switching_promo_suppressed_by_switch(&account_a, &account_b);

    fixture.edit_multiple_accounts(|list| {
        // The valid entry written above, with a deprecated pref added to its prefs.
        let Value::Dict(valid_entry) = &mut list[0] else {
            panic!("the first entry is a dictionary");
        };
        let Some(Value::Dict(valid_prefs)) = valid_entry.get_mut("prefs") else {
            panic!("the first entry has prefs");
        };
        valid_prefs.insert(keys::DEPRECATED_TESTING_PREF.to_string(), Value::Int(123));
        list.push(multi_account_entry(
            &["gaia_c", "gaia_d"],
            Some(Dict::from([(
                keys::DEPRECATED_TESTING_PREF.to_string(),
                Value::Int(456),
            )])),
        ));
        list.push(multi_account_entry(
            &["gaia_b", "gaia_a"],
            Some(Dict::from([(suppressed.to_string(), Value::Bool(true))])),
        ));
        list.push(multi_account_entry(
            &["gaia_a"],
            Some(Dict::from([(suppressed.to_string(), Value::Bool(true))])),
        ));
        list.push(Value::String("malformed_entry".to_string()));
    });
    assert_eq!(fixture.multiple_accounts_list().len(), 5);

    prefs.migrate_obsolete_signin_prefs();
    let migrated_list = fixture.multiple_accounts_list();
    assert_eq!(migrated_list.len(), 1);
    assert!(prefs.is_account_switching_promo_suppressed_by_switch(&account_b, &account_a));
    let remaining_prefs = migrated_list[0]
        .as_dict()
        .and_then(|entry| entry.get("prefs"))
        .and_then(Value::as_dict)
        .expect("the remaining entry has prefs");
    assert!(!remaining_prefs.contains_key(keys::DEPRECATED_TESTING_PREF));

    let (calls, callback) = counting_callback();
    SigninPrefs::observe_signin_prefs_changes(&fixture.registrar, callback);
    SigninPrefsAccessor::new(
        &fixture.service,
        SigninPrefsRegistry::create_pass_key_for_testing(),
    )
    .migrate_obsolete_multiple_accounts_prefs();
    assert_eq!(calls.get(), 0);
}

#[test]
fn account_switching_switch_back_window_start_time() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let account_a = gaia("gaia_a");
    let account_b = gaia("gaia_b");
    let account_c = gaia("gaia_c");
    let start_time = base_time_now();
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&account_a, &account_b),
        None
    );

    let (calls, callback) = counting_callback();
    SigninPrefs::observe_signin_prefs_changes(&fixture.registrar, callback);
    prefs.clear_all_account_switching_switch_back_windows();
    assert_eq!(calls.get(), 0);

    prefs.set_account_switching_promo_suppressed_by_switch(&account_b, &account_a);
    prefs.set_account_switching_switch_back_window_start_time(&account_b, &account_a, start_time);
    assert_eq!(calls.get(), 2);
    calls.set(0);
    assert_eq!(fixture.multiple_accounts_list().len(), 1);
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&account_a, &account_b),
        Some(start_time)
    );
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&account_b, &account_a),
        Some(start_time)
    );
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&account_a, &account_c),
        None
    );

    prefs.clear_all_account_switching_switch_back_windows();
    assert_eq!(calls.get(), 1);
    calls.set(0);
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&account_a, &account_b),
        None
    );
    assert!(prefs.is_account_switching_promo_suppressed_by_switch(&account_a, &account_b));
    assert_eq!(fixture.multiple_accounts_list().len(), 1);

    let later_time = start_time + TimeDelta::from_secs(2 * 60 * 60);
    prefs.set_account_switching_switch_back_window_start_time(&account_a, &account_b, start_time);
    prefs.set_account_switching_switch_back_window_start_time(&account_c, &account_b, later_time);
    prefs.increment_account_switching_switch_back_count(&account_a, &account_b);
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&account_a, &account_b),
        Some(start_time)
    );
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&account_b, &account_c),
        Some(later_time)
    );
    assert_eq!(
        prefs.get_account_switching_switch_back_count(&account_a, &account_b),
        1
    );
    assert_eq!(fixture.multiple_accounts_list().len(), 2);

    prefs.clear_all_account_switching_switch_back_windows();
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&account_a, &account_b),
        None
    );
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&account_b, &account_c),
        None
    );
    assert_eq!(
        prefs.get_account_switching_switch_back_count(&account_a, &account_b),
        0
    );
    assert_eq!(fixture.multiple_accounts_list().len(), 1);

    prefs.set_account_switching_switch_back_window_start_time(&account_b, &account_c, later_time);
    prefs.remove_all_account_prefs_except(&BTreeSet::from([account_a.clone(), account_b.clone()]));
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&account_b, &account_c),
        None
    );

    fixture.edit_multiple_accounts(|list| {
        list.push(multi_account_entry(
            &["gaia_b", "gaia_c"],
            Some(Dict::from([(
                keys::ACCOUNT_SWITCHING_SWITCH_BACK_WINDOW_START_TIME.to_string(),
                Value::String("not_a_timestamp".to_string()),
            )])),
        ));
    });
    assert_eq!(
        prefs.get_account_switching_switch_back_window_start_time(&account_b, &account_c),
        None
    );
    prefs.clear_all_account_switching_switch_back_windows();
    assert_eq!(fixture.multiple_accounts_list().len(), 1);
}

#[test]
fn multiple_accounts_promo_invalid_gaia_ids_check_failures() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let account_a = gaia("gaia_a");
    assert!(panics(|| {
        prefs.increment_account_switching_promo_explicit_dismissal_count(
            &GaiaId::default(),
            &account_a,
        );
    }));
    assert!(panics(|| {
        prefs.get_account_switching_promo_explicit_dismissal_count(&account_a, &GaiaId::default());
    }));
    assert!(panics(|| prefs
        .set_account_switching_promo_suppressed_by_switch(
            &account_a, &account_a
        )));
}

#[test]
fn multiple_accounts_switch_back_window_invalid_gaia_ids_check_failures() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let account_a = gaia("gaia_a");
    let now = base_time_now();
    assert!(panics(|| {
        prefs.set_account_switching_switch_back_window_start_time(
            &GaiaId::default(),
            &account_a,
            now,
        );
    }));
    assert!(panics(|| {
        prefs.set_account_switching_switch_back_window_start_time(&account_a, &account_a, now);
    }));
    assert!(panics(|| {
        prefs.get_account_switching_switch_back_window_start_time(&GaiaId::default(), &account_a);
    }));
    assert!(panics(|| {
        prefs.get_account_switching_switch_back_window_start_time(&account_a, &account_a);
    }));
}

#[test]
fn promo_prefs_use_expected_on_disk_paths() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id_golden");
    let test_time = Time::from_time_t(1_700_000_000);

    // Seed the pref store directly using the exact string keys and hierarchy
    // expected on disk.
    let mut avatar_dict = Dict::new();
    for (key, value) in [
        ("AvatarButtonHistorySyncPromoShownCount", 2),
        ("AvatarButtonHistorySyncPromoUsedCount", 1),
        ("AvatarButtonBatchUploadPromoShownCount", 4),
        ("AvatarButtonBatchUploadPromoUsedCount", 3),
        ("AvatarButtonBatchUploadBookmarkPromoShownCount", 6),
        ("AvatarButtonBatchUploadBookmarkPromoUsedCount", 5),
        (
            "AvatarButtonBatchUploadWindows10DepreciationPromoShownCount",
            8,
        ),
        (
            "AvatarButtonBatchUploadWindows10DepreciationPromoUsedCount",
            7,
        ),
        ("AvatarButtonSigninPromoShownCount", 10),
        ("AvatarButtonSigninPromoUsedCount", 9),
    ] {
        avatar_dict.insert(key.to_string(), Value::Int(value));
    }
    avatar_dict.insert(
        "AvatarButtonSigninPromoLastShownTime".to_string(),
        time_to_value(test_time),
    );
    let mut cross_device_history_dict = Dict::new();
    cross_device_history_dict.insert("shown_count".to_string(), Value::Int(11));
    cross_device_history_dict.insert("dismissed_count".to_string(), Value::Int(1));
    cross_device_history_dict.insert("last_dismissed_time".to_string(), time_to_value(test_time));
    cross_device_history_dict.insert(
        "unknown_future_sibling_key".to_string(),
        Value::String("preserved".to_string()),
    );
    let mut cross_device_dict = Dict::new();
    cross_device_dict.insert(
        "history".to_string(),
        Value::Dict(cross_device_history_dict),
    );
    let mut account_dict = Dict::new();
    account_dict.insert(
        "AvatarButtonPromoCountDictionary".to_string(),
        Value::Dict(avatar_dict),
    );
    account_dict.insert(
        "CrossDevicePromoPrefs".to_string(),
        Value::Dict(cross_device_dict),
    );
    let mut expected_account = account_dict.clone();
    fixture.edit_account_dict(|root| {
        root.insert(gaia_id.as_str().to_string(), Value::Dict(account_dict));
    });

    // The typed accessors read the seeded values from the exact expected paths.
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        2
    );
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_used_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_promo_shown_count(&gaia_id),
        4
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_promo_used_count(&gaia_id),
        3
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_bookmark_promo_shown_count(&gaia_id),
        6
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_bookmark_promo_used_count(&gaia_id),
        5
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_windows10_depreciation_promo_shown_count(&gaia_id),
        8
    );
    assert_eq!(
        prefs.get_avatar_button_batch_upload_windows10_depreciation_promo_used_count(&gaia_id),
        7
    );
    assert_eq!(
        prefs.get_avatar_button_signin_promo_shown_count(&gaia_id),
        10
    );
    assert_eq!(prefs.get_avatar_button_signin_promo_used_count(&gaia_id), 9);
    assert_eq!(
        prefs.get_avatar_button_signin_promo_last_shown_time(&gaia_id),
        Some(test_time)
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, CrossDevicePromoSurface::History),
        CrossDevicePromoState {
            shown_count: 11,
            dismissed_count: 1,
            last_dismissed_time: Some(test_time),
        }
    );

    // Mutating through typed accessors updates only the targeted leaf keys at
    // the exact expected paths while preserving all sibling keys (including
    // unknown keys under `history`).
    prefs.increment_avatar_button_history_sync_promo_shown_count(&gaia_id);
    prefs.set_cross_device_promo_state(
        &gaia_id,
        CrossDevicePromoSurface::History,
        &CrossDevicePromoState {
            shown_count: 12,
            dismissed_count: 1,
            last_dismissed_time: None,
        },
    );
    let Value::Dict(avatar) = expected_account
        .get_mut("AvatarButtonPromoCountDictionary")
        .expect("the avatar dictionary")
    else {
        panic!("the avatar dictionary is a dictionary");
    };
    avatar.insert(
        "AvatarButtonHistorySyncPromoShownCount".to_string(),
        Value::Int(3),
    );
    let Value::Dict(cross_device) = expected_account
        .get_mut("CrossDevicePromoPrefs")
        .expect("the cross-device dictionary")
    else {
        panic!("the cross-device dictionary is a dictionary");
    };
    let expected_history = ensure_dict(cross_device, "history");
    expected_history.insert("shown_count".to_string(), Value::Int(12));
    expected_history.remove("last_dismissed_time");

    let root = fixture.account_prefs_dict();
    assert_eq!(dict_at(&root, gaia_id.as_str()), Some(&expected_account));
}

#[test]
fn promo_prefs_malformed_intermediate_dicts() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id_malformed");
    let history = CrossDevicePromoSurface::History;

    // Seed non-dict values where intermediate sub-dictionaries are expected.
    fixture.edit_account_dict(|root| {
        let account_dict = ensure_dict(root, gaia_id.as_str());
        account_dict.insert(
            "AvatarButtonPromoCountDictionary".to_string(),
            Value::String("not_a_dict".to_string()),
        );
        account_dict.insert("CrossDevicePromoPrefs".to_string(), Value::Int(42));
    });

    // Reads should return default values without crashing.
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        0
    );
    assert_eq!(
        prefs.get_avatar_button_signin_promo_last_shown_time(&gaia_id),
        None
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, history),
        CrossDevicePromoState::default()
    );

    // Also test depth-2 malformed intermediate: "CrossDevicePromoPrefs" is a
    // valid dict, but "history" is a non-dict.
    fixture.edit_account_dict(|root| {
        let account_dict = ensure_dict(root, gaia_id.as_str());
        let cross_device_dict = ensure_dict(account_dict, "CrossDevicePromoPrefs");
        cross_device_dict.insert(
            "history".to_string(),
            Value::String("not_a_dict".to_string()),
        );
    });
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, history),
        CrossDevicePromoState::default()
    );

    // Writes should overwrite malformed intermediates with dictionaries.
    prefs.increment_avatar_button_history_sync_promo_shown_count(&gaia_id);
    prefs.set_cross_device_promo_state(
        &gaia_id,
        history,
        &CrossDevicePromoState {
            shown_count: 5,
            ..CrossDevicePromoState::default()
        },
    );
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        1
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, history),
        CrossDevicePromoState {
            shown_count: 5,
            ..CrossDevicePromoState::default()
        }
    );
}

/// Corrupted on-disk data, level 2: an account entry is not a dict. Reads must
/// return default values, clears must be a no-op, and the first write must
/// replace the corrupted entry with a dict holding only the written key, without
/// affecting other (valid) accounts.
#[test]
fn corrupted_account_entry_is_ignored_on_read_and_overwritten_on_write() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id_corrupted");
    let valid_gaia_id = gaia("gaia_id_valid");
    let time = Time::from_time_t(1_700_000_000);
    let history = CrossDevicePromoSurface::History;

    let mut expected_accounts = Dict::new();
    expected_accounts.insert(
        gaia_id.as_str().to_string(),
        Value::String("not_a_dict".to_string()),
    );
    ensure_dict(&mut expected_accounts, valid_gaia_id.as_str()).insert(
        "ChromeSigninInterceptionRepromptCount".to_string(),
        Value::Int(7),
    );
    fixture.edit_account_dict(|root| *root = expected_accounts.clone());
    assert_eq!(
        prefs.get_chrome_signin_bubble_reprompt_count(&valid_gaia_id),
        7
    );

    // Reads are ignored: every value kind falls back to its default.
    assert_eq!(prefs.get_chrome_signin_bubble_reprompt_count(&gaia_id), 0);
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        0
    );
    assert!(!prefs.get_extensions_explicit_browser_signin(&gaia_id));
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, history),
        CrossDevicePromoState::default()
    );
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&gaia_id),
        ChromeSigninUserChoice::NoChoice
    );

    // Clears are a no-op and leave the corrupted entry untouched.
    prefs.clear_chrome_signin_bubble_reprompt_count(&gaia_id);
    assert_eq!(fixture.account_prefs_dict(), expected_accounts);

    // A nested write replaces the corrupted entry with a dict that contains only
    // the written key. The valid account is untouched.
    prefs.increment_avatar_button_history_sync_promo_shown_count(&gaia_id);
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        1
    );
    ensure_dict(&mut expected_accounts, gaia_id.as_str());
    ensure_dict(
        ensure_dict(&mut expected_accounts, gaia_id.as_str()),
        "AvatarButtonPromoCountDictionary",
    )
    .insert(
        "AvatarButtonHistorySyncPromoShownCount".to_string(),
        Value::Int(1),
    );
    assert_eq!(fixture.account_prefs_dict(), expected_accounts);
    assert_eq!(
        prefs.get_chrome_signin_bubble_reprompt_count(&valid_gaia_id),
        7
    );

    // Further writes at other depths build on the now valid entry.
    prefs.set_chrome_signin_interception_user_choice(&gaia_id, ChromeSigninUserChoice::Signin);
    prefs.set_cross_device_promo_state(
        &gaia_id,
        history,
        &CrossDevicePromoState {
            last_dismissed_time: Some(time),
            ..CrossDevicePromoState::default()
        },
    );
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&gaia_id),
        ChromeSigninUserChoice::Signin
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, history),
        CrossDevicePromoState {
            last_dismissed_time: Some(time),
            ..CrossDevicePromoState::default()
        }
    );
    let account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    account.insert(
        keys::CHROME_SIGNIN_INTERCEPTION_USER_CHOICE.to_string(),
        Value::Int(ChromeSigninUserChoice::Signin as i32),
    );
    let history_dict = ensure_dict(ensure_dict(account, "CrossDevicePromoPrefs"), "history");
    history_dict.insert("shown_count".to_string(), Value::Int(0));
    history_dict.insert("dismissed_count".to_string(), Value::Int(0));
    history_dict.insert("last_dismissed_time".to_string(), time_to_value(time));
    assert_eq!(fixture.account_prefs_dict(), expected_accounts);
}

/// Corrupted on-disk data, level 3: an intermediate dict inside an otherwise
/// valid account entry is not a dict. Reads below it must return default values,
/// clears must be a no-op, and a write below it must replace only that
/// intermediate with a dict, preserving the valid sibling keys of the account.
#[test]
fn corrupted_intermediate_dict_is_ignored_on_read_and_overwritten_on_write() {
    let fixture = Fixture::new();
    let prefs = fixture.prefs();
    let gaia_id = gaia("gaia_id_corrupted");
    let time = Time::from_time_t(1_700_000_000);
    let history = CrossDevicePromoSurface::History;

    let mut expected_accounts = Dict::new();
    let mut account = Dict::new();
    account.insert(
        keys::CHROME_SIGNIN_INTERCEPTION_USER_CHOICE.to_string(),
        Value::Int(ChromeSigninUserChoice::Signin as i32),
    );
    account.insert(
        "AvatarButtonPromoCountDictionary".to_string(),
        Value::String("not_a_dict".to_string()),
    );
    account.insert("CrossDevicePromoPrefs".to_string(), Value::Int(42));
    expected_accounts.insert(gaia_id.as_str().to_string(), Value::Dict(account));
    fixture.edit_account_dict(|root| *root = expected_accounts.clone());

    // Reads below the corrupted intermediates are ignored and fall back to their
    // defaults, while the valid sibling key is still readable.
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        0
    );
    assert_eq!(
        prefs.get_avatar_button_signin_promo_last_shown_time(&gaia_id),
        None
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, history),
        CrossDevicePromoState::default()
    );
    assert_eq!(
        prefs.get_chrome_signin_interception_user_choice(&gaia_id),
        ChromeSigninUserChoice::Signin
    );
    assert_eq!(fixture.account_prefs_dict(), expected_accounts);

    // A write under `CrossDevicePromoPrefs` replaces only that intermediate with
    // a dict. The other corrupted intermediate and the sibling key are untouched.
    prefs.set_cross_device_promo_state(
        &gaia_id,
        history,
        &CrossDevicePromoState {
            shown_count: 5,
            ..CrossDevicePromoState::default()
        },
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, history),
        CrossDevicePromoState {
            shown_count: 5,
            ..CrossDevicePromoState::default()
        }
    );
    let account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    account.remove("CrossDevicePromoPrefs");
    let expected_history = ensure_dict(ensure_dict(account, "CrossDevicePromoPrefs"), "history");
    expected_history.insert("shown_count".to_string(), Value::Int(5));
    expected_history.insert("dismissed_count".to_string(), Value::Int(0));
    assert_eq!(fixture.account_prefs_dict(), expected_accounts);

    // Likewise for `AvatarButtonPromoCountDictionary`.
    prefs.increment_avatar_button_history_sync_promo_shown_count(&gaia_id);
    assert_eq!(
        prefs.get_avatar_button_history_sync_promo_shown_count(&gaia_id),
        1
    );
    let account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    account.remove("AvatarButtonPromoCountDictionary");
    ensure_dict(account, "AvatarButtonPromoCountDictionary").insert(
        "AvatarButtonHistorySyncPromoShownCount".to_string(),
        Value::Int(1),
    );
    assert_eq!(fixture.account_prefs_dict(), expected_accounts);

    // Depth-2 corruption: `CrossDevicePromoPrefs` is a valid dict but `history`
    // is not. Reads are ignored, and a write replaces `history` with a dict that
    // contains only the written keys.
    fixture.edit_account_dict(|root| {
        let account = ensure_dict(root, gaia_id.as_str());
        ensure_dict(account, "CrossDevicePromoPrefs").insert(
            "history".to_string(),
            Value::String("not_a_dict".to_string()),
        );
    });
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, history),
        CrossDevicePromoState::default()
    );
    prefs.set_cross_device_promo_state(
        &gaia_id,
        history,
        &CrossDevicePromoState {
            last_dismissed_time: Some(time),
            ..CrossDevicePromoState::default()
        },
    );
    assert_eq!(
        prefs.get_cross_device_promo_state(&gaia_id, history),
        CrossDevicePromoState {
            last_dismissed_time: Some(time),
            ..CrossDevicePromoState::default()
        }
    );
    let account = ensure_dict(&mut expected_accounts, gaia_id.as_str());
    let expected_history = ensure_dict(ensure_dict(account, "CrossDevicePromoPrefs"), "history");
    expected_history.insert("shown_count".to_string(), Value::Int(0));
    expected_history.insert("last_dismissed_time".to_string(), time_to_value(time));
    assert_eq!(fixture.account_prefs_dict(), expected_accounts);
}

/// A fresh pass key, to call the registry as the C++ test does.
fn pass_key() -> PassKey {
    SigninPrefsRegistry::create_pass_key_for_testing()
}

#[test]
fn registered_prefs_are_non_empty_and_valid() {
    let prefs = SigninPrefsRegistry::get_all(pass_key());
    assert!(!prefs.is_empty());
    for pref in prefs {
        assert!(!pref.key.is_empty());
        assert_ne!(pref.value_type, ValueType::None);
        if pref.is_timestamp {
            assert_eq!(pref.value_type, ValueType::String);
        }
        let found = SigninPrefsRegistry::find(pass_key(), pref.parent_keys(), pref.key);
        assert!(found.is_some_and(|found| std::ptr::eq(found, pref)));
    }
    assert!(SigninPrefsRegistry::find(pass_key(), &[], "UnknownPrefKey").is_none());
    assert!(
        SigninPrefsRegistry::find(pass_key(), &[], keys::PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT)
            .is_some()
    );
    assert!(SigninPrefsRegistry::find(
        pass_key(),
        &[
            keys::CROSS_DEVICE_PROMO_PREFS,
            keys::CROSS_DEVICE_PROMO_HISTORY_DICT_KEY
        ],
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
    )
    .is_some());

    // Multi-account prefs live in a separate registry, so the single-account
    // lookups never find them.
    for key in [
        keys::ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT,
        keys::ACCOUNT_SWITCHING_PROMO_SUPPRESSED_BY_SWITCH,
        keys::ACCOUNT_SWITCHING_SWITCH_BACK_WINDOW_START_TIME,
    ] {
        assert!(SigninPrefsRegistry::find(pass_key(), &[], key).is_none());
    }

    let multi_prefs = SigninPrefsRegistry::get_all_multiple_accounts(pass_key());
    assert!(!multi_prefs.is_empty());
    for pref in multi_prefs {
        assert!(!pref.key.is_empty());
        assert_ne!(pref.value_type, ValueType::None);
        let found =
            SigninPrefsRegistry::find_multiple_accounts(pass_key(), pref.parent_keys(), pref.key);
        assert!(found.is_some_and(|found| std::ptr::eq(found, pref)));
    }
    assert!(SigninPrefsRegistry::find_multiple_accounts(
        pass_key(),
        &[],
        keys::PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT
    )
    .is_none());
}

#[test]
fn is_valid_value_validates_types_and_timestamps() {
    let now = base_time_now();
    let valid = |parents: &[&str], key: &str, value: Value| {
        SigninPrefsRegistry::is_valid_value(pass_key(), parents, key, &value)
    };
    let valid_multi = |parents: &[&str], key: &str, value: Value| {
        SigninPrefsRegistry::is_valid_multiple_accounts_value(pass_key(), parents, key, &value)
    };

    // Integer preference: accepts integers, rejects strings and booleans.
    let count = keys::PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT;
    assert!(valid(&[], count, Value::Int(3)));
    assert!(!valid(&[], count, Value::String("3".to_string())));
    assert!(!valid(&[], count, Value::Bool(true)));

    // Boolean preference: accepts booleans, rejects integers.
    let enabled = keys::EXTENSIONS_EXPLICIT_BROWSER_SIGNIN_ENABLED;
    assert!(valid(&[], enabled, Value::Bool(true)));
    assert!(!valid(&[], enabled, Value::Int(1)));

    // String preference: accepts strings, rejects integers.
    let hash = keys::ACCOUNT_SWITCHING_SOURCE_ACCOUNT_HASH;
    assert!(valid(&[], hash, Value::String("base64_hash".to_string())));
    assert!(!valid(&[], hash, Value::Int(12345)));

    // Timestamp preference: accepts valid time values, rejects arbitrary strings
    // and integers.
    let signout = keys::CHROME_LAST_SIGNOUT_TIME;
    assert!(valid(&[], signout, time_to_value(now)));
    assert!(!valid(
        &[],
        signout,
        Value::String("not_a_timestamp".to_string())
    ));
    assert!(!valid(&[], signout, Value::Int(12345)));

    // Nested preference under CrossDevicePromoPrefs.history.
    let history_parents: &[&str] = &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS;
    assert!(valid(
        history_parents,
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
        Value::Int(2)
    ));
    assert!(!valid(
        history_parents,
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
        Value::String("2".to_string())
    ));

    // The same leaf key at the top level is not registered.
    assert!(!valid(
        &[],
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
        Value::Int(2)
    ));

    // Dictionary containers cannot be set as leaf values.
    assert!(!valid(
        &[],
        keys::CROSS_DEVICE_PROMO_PREFS,
        Value::Dict(Dict::new())
    ));
    assert!(!valid(
        &[],
        keys::AVATAR_BUTTON_PROMO_COUNT_DICTIONARY,
        Value::Dict(Dict::new())
    ));
    assert!(!valid(
        &keys::CROSS_DEVICE_PROMO_ROOT_PARENTS,
        keys::CROSS_DEVICE_PROMO_HISTORY_DICT_KEY,
        Value::Dict(Dict::new())
    ));

    // An unknown key, or a multi-account key, is always rejected by the
    // single-account validator.
    assert!(!valid(&[], "UnknownPrefKey", Value::Int(1)));
    assert!(!valid(
        &[],
        keys::ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT,
        Value::Int(1)
    ));
    assert!(!valid(
        &[],
        keys::ACCOUNT_SWITCHING_PROMO_SUPPRESSED_BY_SWITCH,
        Value::Bool(true)
    ));
    assert!(!valid(
        &[],
        keys::ACCOUNT_SWITCHING_SWITCH_BACK_WINDOW_START_TIME,
        time_to_value(now)
    ));

    // The multi-account validator accepts its own keys, and rejects the others.
    assert!(valid_multi(
        &[],
        keys::ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT,
        Value::Int(1)
    ));
    assert!(!valid_multi(
        &[],
        keys::ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT,
        Value::Bool(true)
    ));
    assert!(valid_multi(
        &[],
        keys::ACCOUNT_SWITCHING_SWITCH_BACK_WINDOW_START_TIME,
        time_to_value(now)
    ));
    assert!(!valid_multi(
        &[],
        keys::ACCOUNT_SWITCHING_SWITCH_BACK_WINDOW_START_TIME,
        Value::String("not_a_timestamp".to_string())
    ));
    assert!(!valid_multi(&[], count, Value::Int(1)));
}

#[cfg(test)]
mod accessor_tests;

#[cfg(test)]
mod registration_tests;
