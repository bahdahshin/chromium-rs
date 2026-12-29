// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the `TEST_P` tests of `PrefHashFilterTest` in
//! `pref_hash_filter_unittest.cc`, with the same inputs and expected values.
//! Each test runs for both enforcement levels of `INSTANTIATE_TEST_SUITE_P`.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::value::{Dict, Value};
use chromium_mojom::services::preferences::public::mojom::preferences::TrackedPreferenceMetadata_EnforcementLevel;
use chromium_mojom::services::preferences::public::mojom::tracked_preference_validation_delegate::TrackedPreferenceValidationDelegate_ValueState as ValueState;

use components_prefs_s1::dotted_path::{find_by_dotted_path, set_by_dotted_path};

use super::fixture::*;
use super::PrefHashFilter;
use crate::interceptable_pref_filter::InterceptablePrefFilter;
use crate::pref_hash_store::PrefHashStore;
use crate::pref_names::TRACKED_PREFERENCES_RESET;
use crate::tracked_preference_histogram_names::{
    TRACKED_PREF_HISTOGRAM_NEW_VALUE_SERIALIZED, TRACKED_PREF_HISTOGRAM_RESET,
    TRACKED_PREF_HISTOGRAM_WANTED_RESET,
};

/// Runs `f` for each enforcement level, as `GetParam()` does.
fn for_each_level(mut f: impl FnMut(Fixture)) {
    for level in ENFORCEMENT_LEVELS {
        f(Fixture::new(level));
    }
}

#[test]
fn empty_and_unchanged() {
    for_each_level(|mut f| {
        f.do_filter_on_load(false);
        // All paths checked.
        assert_eq!(
            test_tracked_prefs().len(),
            f.mock_pref_hash_store.checked_paths_count()
        );
        // No paths stored, since they all return UNCHANGED.
        assert_eq!(0, f.mock_pref_hash_store.stored_paths_count());
        // Nothing was in the contents, so the checked value is null for all.
        for (_, name, _, _, _) in test_tracked_prefs() {
            let (value, _) = f.mock_pref_hash_store.checked_value(name).expect("checked");
            assert!(value.is_none());
        }
        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());
        f.verify_recorded_reset(false);

        // The delegate saw all paths, and all unchanged.
        assert_eq!(
            test_tracked_prefs().len(),
            f.validation.recorded_validations_count()
        );
        assert_eq!(
            test_tracked_prefs().len(),
            f.validation
                .count_validations_of_state(ValueState::UNCHANGED_HMAC)
        );
    });
}

#[test]
fn stamp_super_mac_alters_store() {
    for_each_level(|mut f| {
        f.mock_pref_hash_store.set_stamp_super_mac_result(true);
        f.do_filter_on_load(true);
        // No paths stored, since they all return UNCHANGED. The StampSuperMAC
        // result is the only reason the prefs were considered altered.
        assert_eq!(0, f.mock_pref_hash_store.stored_paths_count());
    });
}

#[test]
fn filter_tracked_pref_update() {
    for_each_level(|f| {
        let mut root = Dict::new();
        let expected = "string value";
        root.insert(ATOMIC_PREF.to_owned(), Value::String(expected.to_owned()));

        // No path is stored on FilterUpdate.
        f.filter.borrow_mut().filter_update(ATOMIC_PREF);
        assert_eq!(0, f.mock_pref_hash_store.stored_paths_count());

        // One path is stored on FilterSerializeData.
        let done = Rc::new(Cell::new(false));
        let done_flag = Rc::clone(&done);
        f.mock_pref_hash_store
            .set_transaction_completion_callback(Box::new(move || done_flag.set(true)));
        let _callbacks = f.filter.borrow_mut().filter_serialize_data(&mut root);
        f.task_queue.run_until_idle(); // Ensure any posted tasks are run.
        assert!(done.get());
        assert_eq!(1, f.mock_pref_hash_store.stored_paths_count());
        let (stored, strategy) = f
            .mock_pref_hash_store
            .stored_value(ATOMIC_PREF)
            .expect("stored");
        assert_eq!(Some(Value::String(expected.to_owned())), stored);
        assert_eq!(Strategy::Atomic, strategy);

        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());
        f.verify_recorded_reset(false);
    });
}

#[test]
fn filter_tracked_pref_clearing() {
    for_each_level(|f| {
        // The value is not in the contents, as if it was just cleared.
        let mut root = Dict::new();

        // No path is stored on FilterUpdate.
        f.filter.borrow_mut().filter_update(ATOMIC_PREF);
        assert_eq!(0, f.mock_pref_hash_store.stored_paths_count());

        // One path is stored on FilterSerializeData, with no value.
        let _callbacks = f.filter.borrow_mut().filter_serialize_data(&mut root);
        assert_eq!(1, f.mock_pref_hash_store.stored_paths_count());
        let (stored, strategy) = f
            .mock_pref_hash_store
            .stored_value(ATOMIC_PREF)
            .expect("stored");
        assert!(stored.is_none());
        assert_eq!(Strategy::Atomic, strategy);

        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());
        f.verify_recorded_reset(false);
    });
}

#[test]
fn filter_split_pref_update() {
    for_each_level(|f| {
        let mut expected = Dict::new();
        expected.insert("a".to_owned(), Value::String("foo".to_owned()));
        expected.insert("b".to_owned(), Value::Int(1234));
        let mut root = Dict::new();
        root.insert(SPLIT_PREF.to_owned(), Value::Dict(expected.clone()));

        // No path is stored on FilterUpdate.
        f.filter.borrow_mut().filter_update(SPLIT_PREF);
        assert_eq!(0, f.mock_pref_hash_store.stored_paths_count());

        // One path is stored on FilterSerializeData.
        let done = Rc::new(Cell::new(false));
        let done_flag = Rc::clone(&done);
        f.mock_pref_hash_store
            .set_transaction_completion_callback(Box::new(move || done_flag.set(true)));
        let _callbacks = f.filter.borrow_mut().filter_serialize_data(&mut root);
        f.task_queue.run_until_idle();
        assert!(done.get());
        assert_eq!(1, f.mock_pref_hash_store.stored_paths_count());
        let (stored, strategy) = f
            .mock_pref_hash_store
            .stored_value(SPLIT_PREF)
            .expect("stored");
        // The dictionary contents are compared directly.
        assert_eq!(Some(Value::Dict(expected)), stored);
        assert_eq!(Strategy::Split, strategy);

        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());
        f.verify_recorded_reset(false);
    });
}

#[test]
fn filter_tracked_split_pref_clearing() {
    for_each_level(|f| {
        let mut root = Dict::new();

        f.filter.borrow_mut().filter_update(SPLIT_PREF);
        assert_eq!(0, f.mock_pref_hash_store.stored_paths_count());

        let _callbacks = f.filter.borrow_mut().filter_serialize_data(&mut root);
        assert_eq!(1, f.mock_pref_hash_store.stored_paths_count());
        let (stored, strategy) = f
            .mock_pref_hash_store
            .stored_value(SPLIT_PREF)
            .expect("stored");
        assert!(stored.is_none());
        assert_eq!(Strategy::Split, strategy);

        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());
        f.verify_recorded_reset(false);
    });
}

#[test]
fn filter_untracked_pref_update() {
    for_each_level(|f| {
        let mut root = Dict::new();
        root.insert(
            "untracked".to_owned(),
            Value::String("some value".to_owned()),
        );
        f.filter.borrow_mut().filter_update("untracked");

        // No paths are stored on FilterUpdate.
        assert_eq!(0, f.mock_pref_hash_store.stored_paths_count());

        // Nor on FilterSerializeData.
        let _callbacks = f.filter.borrow_mut().filter_serialize_data(&mut root);
        assert_eq!(0, f.mock_pref_hash_store.stored_paths_count());

        // No transaction is even started if there are no updates to perform.
        assert_eq!(0, f.mock_pref_hash_store.transactions_performed());
    });
}

#[test]
fn multiple_prefs_filter_serialize_data() {
    for_each_level(|f| {
        let expected_atomic_val = 1;
        let expected_atomic3_val = 5;
        let mut expected_split = Dict::new();
        expected_split.insert("a".to_owned(), Value::Bool(true));

        let mut root = Dict::new();
        root.insert(ATOMIC_PREF.to_owned(), Value::Int(expected_atomic_val));
        root.insert(ATOMIC_PREF2.to_owned(), Value::Int(2));
        root.insert(ATOMIC_PREF3.to_owned(), Value::Int(3));
        root.insert("untracked".to_owned(), Value::Int(4));
        root.insert(SPLIT_PREF.to_owned(), Value::Dict(expected_split.clone()));
        // Only ATOMIC_PREF, ATOMIC_PREF3 and SPLIT_PREF are updated.
        f.filter.borrow_mut().filter_update(ATOMIC_PREF);
        f.filter.borrow_mut().filter_update(ATOMIC_PREF3);
        f.filter.borrow_mut().filter_update(SPLIT_PREF);
        root.insert(ATOMIC_PREF3.to_owned(), Value::Int(expected_atomic3_val));

        let done = Rc::new(Cell::new(false));
        let done_flag = Rc::clone(&done);
        f.mock_pref_hash_store
            .set_transaction_completion_callback(Box::new(move || done_flag.set(true)));
        let _callbacks = f.filter.borrow_mut().filter_serialize_data(&mut root);
        f.task_queue.run_until_idle();
        assert!(done.get());

        assert_eq!(3, f.mock_pref_hash_store.stored_paths_count());
        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());

        let (atomic1, s1) = f
            .mock_pref_hash_store
            .stored_value(ATOMIC_PREF)
            .expect("stored");
        assert_eq!(Some(Value::Int(expected_atomic_val)), atomic1);
        assert_eq!(Strategy::Atomic, s1);

        let (atomic3, s3) = f
            .mock_pref_hash_store
            .stored_value(ATOMIC_PREF3)
            .expect("stored");
        assert_eq!(Some(Value::Int(expected_atomic3_val)), atomic3);
        assert_eq!(Strategy::Atomic, s3);

        let (split, ss) = f
            .mock_pref_hash_store
            .stored_value(SPLIT_PREF)
            .expect("stored");
        assert_eq!(Some(Value::Dict(expected_split)), split);
        assert_eq!(Strategy::Split, ss);
    });
}

fn dict_from(pairs: &[(&str, Value)]) -> Dict {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

#[test]
fn filter_serialize_data_records_new_value_serialized_histogram() {
    for_each_level(|f| {
        let mut root = dict_from(&[
            (ATOMIC_PREF, Value::Int(1)),
            (ATOMIC_PREF3, Value::Int(3)),
            (
                SPLIT_PREF,
                Value::Dict(dict_from(&[("a", Value::Bool(true))])),
            ),
            ("untracked", Value::Int(4)),
        ]);

        // Update multiple tracked prefs, an untracked pref, and update one
        // tracked pref twice.
        f.filter.borrow_mut().filter_update(ATOMIC_PREF);
        f.filter.borrow_mut().filter_update(ATOMIC_PREF); // Duplicate update.
        f.filter.borrow_mut().filter_update(ATOMIC_PREF3);
        f.filter.borrow_mut().filter_update(SPLIT_PREF);
        f.filter.borrow_mut().filter_update("untracked");

        let done = Rc::new(Cell::new(false));
        let done_flag = Rc::clone(&done);
        f.mock_pref_hash_store
            .set_transaction_completion_callback(Box::new(move || done_flag.set(true)));
        let _callbacks = f.filter.borrow_mut().filter_serialize_data(&mut root);
        f.task_queue.run_until_idle();
        assert!(done.get());

        // kAtomicPref (id 0), kSplitPref (id 2) and kAtomicPref3 (id 5) get
        // one sample each. "untracked" is not tracked.
        f.expect_bucket_count(TRACKED_PREF_HISTOGRAM_NEW_VALUE_SERIALIZED, 0, 1);
        f.expect_bucket_count(TRACKED_PREF_HISTOGRAM_NEW_VALUE_SERIALIZED, 2, 1);
        f.expect_bucket_count(TRACKED_PREF_HISTOGRAM_NEW_VALUE_SERIALIZED, 5, 1);
        f.expect_total_count(TRACKED_PREF_HISTOGRAM_NEW_VALUE_SERIALIZED, 3);

        // A subsequent serialize with no new changes emits nothing further.
        let _callbacks = f.filter.borrow_mut().filter_serialize_data(&mut root);
        f.expect_total_count(TRACKED_PREF_HISTOGRAM_NEW_VALUE_SERIALIZED, 3);
    });
}

#[test]
fn unknown_null_value() {
    for_each_level(|mut f| {
        assert!(!f.pref_store_contents.contains_key(ATOMIC_PREF));
        assert!(find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF).is_none());
        // Null values are always trusted by the PrefHashStore.
        f.mock_pref_hash_store
            .set_check_result(ATOMIC_PREF, ValueState::TRUSTED_NULL_VALUE);
        f.mock_pref_hash_store
            .set_check_result(SPLIT_PREF, ValueState::TRUSTED_NULL_VALUE);
        f.do_filter_on_load(false);
        assert_eq!(
            test_tracked_prefs().len(),
            f.mock_pref_hash_store.checked_paths_count()
        );
        assert_eq!(2, f.mock_pref_hash_store.stored_paths_count());
        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());

        let (stored_atomic, s_atomic) = f
            .mock_pref_hash_store
            .stored_value(ATOMIC_PREF)
            .expect("stored");
        assert!(stored_atomic.is_none());
        assert_eq!(Strategy::Atomic, s_atomic);

        let (stored_split, s_split) = f
            .mock_pref_hash_store
            .stored_value(SPLIT_PREF)
            .expect("stored");
        assert!(stored_split.is_none());
        assert_eq!(Strategy::Split, s_split);

        // The delegate saw all prefs, two of which had the expected state.
        assert_eq!(
            test_tracked_prefs().len(),
            f.validation.recorded_validations_count()
        );
        assert_eq!(
            2,
            f.validation
                .count_validations_of_state(ValueState::TRUSTED_NULL_VALUE)
        );
        assert_eq!(
            test_tracked_prefs().len() - 2,
            f.validation
                .count_validations_of_state(ValueState::UNCHANGED_HMAC)
        );

        let split_event = f.validation.event_for_path(SPLIT_PREF).expect("validated");
        assert_eq!(Strategy::Split, split_event.strategy);
        assert!(!split_event.is_personal);
        let atomic_event = f.validation.event_for_path(ATOMIC_PREF).expect("validated");
        assert_eq!(Strategy::Atomic, atomic_event.strategy);
        assert!(atomic_event.is_personal);
    });
}

#[test]
fn initial_value_unknown() {
    for_each_level(|mut f| {
        let expected_atomic = "string value";
        let expected_split = dict_from(&[
            ("a", Value::String("foo".to_owned())),
            ("b", Value::Int(1234)),
        ]);
        f.set_contents(ATOMIC_PREF, Value::String(expected_atomic.to_owned()));
        f.set_contents(SPLIT_PREF, Value::Dict(expected_split.clone()));
        assert!(f.pref_store_contents.contains_key(ATOMIC_PREF));
        assert!(find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF).is_some());

        f.mock_pref_hash_store
            .set_check_result(ATOMIC_PREF, ValueState::UNTRUSTED_UNKNOWN_VALUE);
        f.mock_pref_hash_store
            .set_check_result(SPLIT_PREF, ValueState::UNTRUSTED_UNKNOWN_VALUE);
        let enforcing = f.level() == TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD;
        // If we are enforcing, expect this to report changes.
        f.do_filter_on_load(enforcing);
        assert_eq!(
            test_tracked_prefs().len(),
            f.mock_pref_hash_store.checked_paths_count()
        );
        assert_eq!(2, f.mock_pref_hash_store.stored_paths_count());
        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());

        assert_eq!(
            test_tracked_prefs().len(),
            f.validation.recorded_validations_count()
        );
        assert_eq!(
            2,
            f.validation
                .count_validations_of_state(ValueState::UNTRUSTED_UNKNOWN_VALUE)
        );
        assert_eq!(
            test_tracked_prefs().len() - 2,
            f.validation
                .count_validations_of_state(ValueState::UNCHANGED_HMAC)
        );

        let (_, s_atomic) = f
            .mock_pref_hash_store
            .stored_value(ATOMIC_PREF)
            .expect("stored");
        let (_, s_split) = f
            .mock_pref_hash_store
            .stored_value(SPLIT_PREF)
            .expect("stored");
        assert_eq!(Strategy::Atomic, s_atomic);
        assert_eq!(Strategy::Split, s_split);
        if enforcing {
            assert!(!f.pref_store_contents.contains_key(ATOMIC_PREF));
            assert!(f
                .mock_pref_hash_store
                .stored_value(ATOMIC_PREF)
                .expect("stored")
                .0
                .is_none());
            assert!(find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF).is_none());
            assert!(f
                .mock_pref_hash_store
                .stored_value(SPLIT_PREF)
                .expect("stored")
                .0
                .is_none());
            f.verify_recorded_reset(true);
        } else {
            assert_eq!(
                f.pref_store_contents.get(ATOMIC_PREF),
                Some(&Value::String(expected_atomic.to_owned()))
            );
            assert_eq!(
                f.mock_pref_hash_store
                    .stored_value(ATOMIC_PREF)
                    .expect("stored")
                    .0,
                Some(Value::String(expected_atomic.to_owned()))
            );
            assert_eq!(
                find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF),
                Some(&Value::Dict(expected_split.clone()))
            );
            assert_eq!(
                f.mock_pref_hash_store
                    .stored_value(SPLIT_PREF)
                    .expect("stored")
                    .0,
                Some(Value::Dict(expected_split))
            );
            f.verify_recorded_reset(false);
        }
    });
}

#[test]
fn initial_value_trusted_unknown() {
    for_each_level(|mut f| {
        let expected_atomic = "test";
        let expected_split = dict_from(&[
            ("a", Value::String("foo".to_owned())),
            ("b", Value::Int(1234)),
        ]);
        f.set_contents(ATOMIC_PREF, Value::String(expected_atomic.to_owned()));
        f.set_contents(SPLIT_PREF, Value::Dict(expected_split.clone()));

        f.mock_pref_hash_store
            .set_check_result(ATOMIC_PREF, ValueState::TRUSTED_UNKNOWN_VALUE);
        f.mock_pref_hash_store
            .set_check_result(SPLIT_PREF, ValueState::TRUSTED_UNKNOWN_VALUE);
        f.do_filter_on_load(false);
        assert_eq!(
            test_tracked_prefs().len(),
            f.mock_pref_hash_store.checked_paths_count()
        );
        assert_eq!(2, f.mock_pref_hash_store.stored_paths_count());
        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());

        assert_eq!(
            test_tracked_prefs().len(),
            f.validation.recorded_validations_count()
        );
        assert_eq!(
            2,
            f.validation
                .count_validations_of_state(ValueState::TRUSTED_UNKNOWN_VALUE)
        );
        assert_eq!(
            test_tracked_prefs().len() - 2,
            f.validation
                .count_validations_of_state(ValueState::UNCHANGED_HMAC)
        );

        // Seeding is always allowed for trusted unknown values.
        assert_eq!(
            f.pref_store_contents.get(ATOMIC_PREF),
            Some(&Value::String(expected_atomic.to_owned()))
        );
        assert_eq!(
            f.mock_pref_hash_store
                .stored_value(ATOMIC_PREF)
                .expect("stored"),
            (
                Some(Value::String(expected_atomic.to_owned())),
                Strategy::Atomic
            )
        );
        assert_eq!(
            find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF),
            Some(&Value::Dict(expected_split.clone()))
        );
        assert_eq!(
            f.mock_pref_hash_store
                .stored_value(SPLIT_PREF)
                .expect("stored"),
            (Some(Value::Dict(expected_split)), Strategy::Split)
        );
    });
}

#[test]
fn initial_value_changed() {
    for_each_level(|mut f| {
        let expected_atomic = 1234;
        let initial_split = dict_from(&[
            ("a", Value::String("foo".to_owned())),
            ("b", Value::Int(1234)),
            ("c", Value::Int(56)),
            ("d", Value::Bool(false)),
        ]);
        let expected_final_split = dict_from(&[("b", Value::Int(1234)), ("d", Value::Bool(false))]);

        f.set_contents(ATOMIC_PREF, Value::Int(expected_atomic));
        f.set_contents(SPLIT_PREF, Value::Dict(initial_split.clone()));

        f.mock_pref_hash_store
            .set_check_result(ATOMIC_PREF, ValueState::CHANGED_HMAC);
        f.mock_pref_hash_store
            .set_check_result(SPLIT_PREF, ValueState::CHANGED_HMAC);
        f.mock_pref_hash_store
            .set_invalid_keys_result(SPLIT_PREF, &["a", "c"]);

        let enforcing = f.level() == TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD;
        f.do_filter_on_load(enforcing);
        assert_eq!(
            test_tracked_prefs().len(),
            f.mock_pref_hash_store.checked_paths_count()
        );
        assert_eq!(2, f.mock_pref_hash_store.stored_paths_count());
        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());

        let (_, s_atomic) = f
            .mock_pref_hash_store
            .stored_value(ATOMIC_PREF)
            .expect("stored");
        let (_, s_split) = f
            .mock_pref_hash_store
            .stored_value(SPLIT_PREF)
            .expect("stored");
        assert_eq!(Strategy::Atomic, s_atomic);
        assert_eq!(Strategy::Split, s_split);
        if enforcing {
            // The atomic pref was cleared, and the hash for null was stored.
            assert!(!f.pref_store_contents.contains_key(ATOMIC_PREF));
            assert!(f
                .mock_pref_hash_store
                .stored_value(ATOMIC_PREF)
                .expect("stored")
                .0
                .is_none());

            // The split pref was only stripped of its invalid keys.
            assert_eq!(
                find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF),
                Some(&Value::Dict(expected_final_split.clone()))
            );
            assert_eq!(
                f.mock_pref_hash_store
                    .stored_value(SPLIT_PREF)
                    .expect("stored")
                    .0,
                Some(Value::Dict(expected_final_split))
            );
            f.verify_recorded_reset(true);
        } else {
            // The value remained intact and its hash was updated to match it.
            assert_eq!(
                f.pref_store_contents.get(ATOMIC_PREF),
                Some(&Value::Int(expected_atomic))
            );
            assert_eq!(
                f.mock_pref_hash_store
                    .stored_value(ATOMIC_PREF)
                    .expect("stored")
                    .0,
                Some(Value::Int(expected_atomic))
            );
            assert_eq!(
                find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF),
                Some(&Value::Dict(initial_split.clone()))
            );
            assert_eq!(
                f.mock_pref_hash_store
                    .stored_value(SPLIT_PREF)
                    .expect("stored")
                    .0,
                Some(Value::Dict(initial_split))
            );
            f.verify_recorded_reset(false);
        }
    });
}

#[test]
fn initial_value_changed_via_hmac_fallback() {
    for_each_level(|mut f| {
        let expected_atomic = 1234;
        let initial_split = dict_from(&[
            ("a", Value::String("foo".to_owned())),
            ("b", Value::Int(1234)),
            ("c", Value::Int(56)),
            ("d", Value::Bool(false)),
        ]);
        let expected_final_split = dict_from(&[("b", Value::Int(1234)), ("d", Value::Bool(false))]);

        f.set_contents(ATOMIC_PREF, Value::Int(expected_atomic));
        f.set_contents(SPLIT_PREF, Value::Dict(initial_split.clone()));

        f.mock_pref_hash_store
            .set_check_result(ATOMIC_PREF, ValueState::CHANGED_VIA_HMAC_FALLBACK);
        f.mock_pref_hash_store
            .set_check_result(SPLIT_PREF, ValueState::CHANGED_VIA_HMAC_FALLBACK);
        f.mock_pref_hash_store
            .set_invalid_keys_result(SPLIT_PREF, &["a", "c"]);

        let enforcing = f.level() == TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD;
        f.do_filter_on_load(enforcing);
        assert_eq!(
            2,
            f.validation
                .count_validations_of_state(ValueState::CHANGED_VIA_HMAC_FALLBACK)
        );

        if enforcing {
            assert!(!f.pref_store_contents.contains_key(ATOMIC_PREF));
            assert_eq!(
                find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF),
                Some(&Value::Dict(expected_final_split))
            );
            f.expect_bucket_count(TRACKED_PREF_HISTOGRAM_RESET, 0, 1);
            f.expect_bucket_count(TRACKED_PREF_HISTOGRAM_RESET, 2, 1);
            f.expect_total_count(TRACKED_PREF_HISTOGRAM_WANTED_RESET, 0);
            f.verify_recorded_reset(true);
        } else {
            assert_eq!(
                f.pref_store_contents.get(ATOMIC_PREF),
                Some(&Value::Int(expected_atomic))
            );
            assert_eq!(
                find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF),
                Some(&Value::Dict(initial_split))
            );
            f.expect_bucket_count(TRACKED_PREF_HISTOGRAM_WANTED_RESET, 0, 1);
            f.expect_bucket_count(TRACKED_PREF_HISTOGRAM_WANTED_RESET, 2, 1);
            f.expect_total_count(TRACKED_PREF_HISTOGRAM_RESET, 0);
            f.verify_recorded_reset(false);
        }
    });
}

#[test]
fn empty_cleared() {
    for_each_level(|mut f| {
        assert!(!f.pref_store_contents.contains_key(ATOMIC_PREF));
        assert!(find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF).is_none());
        f.mock_pref_hash_store
            .set_check_result(ATOMIC_PREF, ValueState::CLEARED_HMAC);
        f.mock_pref_hash_store
            .set_check_result(SPLIT_PREF, ValueState::CLEARED_HMAC);
        f.do_filter_on_load(false);
        assert_eq!(
            test_tracked_prefs().len(),
            f.mock_pref_hash_store.checked_paths_count()
        );
        assert_eq!(2, f.mock_pref_hash_store.stored_paths_count());
        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());

        // The delegate saw all prefs, two of which had the expected state.
        assert_eq!(
            test_tracked_prefs().len(),
            f.validation.recorded_validations_count()
        );
        assert_eq!(
            2,
            f.validation
                .count_validations_of_state(ValueState::CLEARED_HMAC)
        );
        assert_eq!(
            test_tracked_prefs().len() - 2,
            f.validation
                .count_validations_of_state(ValueState::UNCHANGED_HMAC)
        );

        // Regardless of the enforcement level, only the hash for null is
        // restored. The value itself is still null.
        assert!(!f.pref_store_contents.contains_key(ATOMIC_PREF));
        assert_eq!(
            f.mock_pref_hash_store
                .stored_value(ATOMIC_PREF)
                .expect("stored"),
            (None, Strategy::Atomic)
        );
        assert!(find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF).is_none());
        assert_eq!(
            f.mock_pref_hash_store
                .stored_value(SPLIT_PREF)
                .expect("stored"),
            (None, Strategy::Split)
        );
    });
}

#[test]
fn dont_reset_report_only() {
    for_each_level(|mut f| {
        let expected_atomic = 1;
        let expected_atomic2 = 2;
        let expected_report_only = 3;
        let expected_report_only_split = dict_from(&[("a", Value::Int(1234))]);

        f.set_contents(ATOMIC_PREF, Value::Int(expected_atomic));
        f.set_contents(ATOMIC_PREF2, Value::Int(expected_atomic2));
        f.set_contents(REPORT_ONLY_PREF, Value::Int(expected_report_only));
        f.set_contents(
            REPORT_ONLY_SPLIT_PREF,
            Value::Dict(expected_report_only_split.clone()),
        );

        f.mock_pref_hash_store
            .set_check_result(ATOMIC_PREF, ValueState::CHANGED_HMAC);
        f.mock_pref_hash_store
            .set_check_result(ATOMIC_PREF2, ValueState::CHANGED_HMAC);
        f.mock_pref_hash_store
            .set_check_result(REPORT_ONLY_PREF, ValueState::CHANGED_HMAC);
        f.mock_pref_hash_store
            .set_check_result(REPORT_ONLY_SPLIT_PREF, ValueState::CHANGED_HMAC);

        let enforcing = f.level() == TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD;
        f.do_filter_on_load(enforcing);
        // All prefs are checked, and a new hash is stored for each tested pref.
        assert_eq!(
            test_tracked_prefs().len(),
            f.mock_pref_hash_store.checked_paths_count()
        );
        assert_eq!(4, f.mock_pref_hash_store.stored_paths_count());
        assert_eq!(1, f.mock_pref_hash_store.transactions_performed());

        // The delegate saw all prefs, four of which had the expected state.
        assert_eq!(
            test_tracked_prefs().len(),
            f.validation.recorded_validations_count()
        );
        assert_eq!(
            4,
            f.validation
                .count_validations_of_state(ValueState::CHANGED_HMAC)
        );
        assert_eq!(
            test_tracked_prefs().len() - 4,
            f.validation
                .count_validations_of_state(ValueState::UNCHANGED_HMAC)
        );

        // Whatever the enforcement level, a report-only pref is never reset.
        assert!(f.pref_store_contents.contains_key(REPORT_ONLY_PREF));
        assert!(find_by_dotted_path(&f.pref_store_contents, REPORT_ONLY_SPLIT_PREF).is_some());
        assert_eq!(
            f.mock_pref_hash_store
                .stored_value(REPORT_ONLY_PREF)
                .expect("stored")
                .0,
            Some(Value::Int(expected_report_only))
        );
        assert_eq!(
            f.mock_pref_hash_store
                .stored_value(REPORT_ONLY_SPLIT_PREF)
                .expect("stored")
                .0,
            Some(Value::Dict(expected_report_only_split))
        );

        if enforcing {
            assert!(!f.pref_store_contents.contains_key(ATOMIC_PREF));
            assert!(!f.pref_store_contents.contains_key(ATOMIC_PREF2));
            assert!(f
                .mock_pref_hash_store
                .stored_value(ATOMIC_PREF)
                .expect("stored")
                .0
                .is_none());
            assert!(f
                .mock_pref_hash_store
                .stored_value(ATOMIC_PREF2)
                .expect("stored")
                .0
                .is_none());
            f.verify_recorded_reset(true);
        } else {
            assert_eq!(
                f.pref_store_contents.get(ATOMIC_PREF),
                Some(&Value::Int(expected_atomic))
            );
            assert_eq!(
                f.mock_pref_hash_store
                    .stored_value(ATOMIC_PREF)
                    .expect("stored")
                    .0,
                Some(Value::Int(expected_atomic))
            );
            assert_eq!(
                f.pref_store_contents.get(ATOMIC_PREF2),
                Some(&Value::Int(expected_atomic2))
            );
            assert_eq!(
                f.mock_pref_hash_store
                    .stored_value(ATOMIC_PREF2)
                    .expect("stored")
                    .0,
                Some(Value::Int(expected_atomic2))
            );
            f.verify_recorded_reset(false);
        }
    });
}

#[test]
fn call_filter_serialize_data_callbacks() {
    for_each_level(|f| {
        let mut root = dict_from(&[
            (ATOMIC_PREF, Value::Int(1)),
            (ATOMIC_PREF2, Value::Int(2)),
            (
                SPLIT_PREF,
                Value::Dict(dict_from(&[("a", Value::Bool(true))])),
            ),
        ]);
        // Skip updating ATOMIC_PREF2.
        f.filter.borrow_mut().filter_update(ATOMIC_PREF);
        f.filter.borrow_mut().filter_update(SPLIT_PREF);

        let (before_write, after_write) = f.filter.borrow_mut().filter_serialize_data(&mut root);
        let before_write = before_write.expect("a before-write callback");

        // Prefs are cleared from the external validation store only once the
        // before-write callback runs.
        assert_eq!(
            0,
            f.mock_external_validation_hash_store_contents
                .cleared_paths_count()
        );
        before_write();
        assert_eq!(
            2,
            f.mock_external_validation_hash_store_contents
                .cleared_paths_count()
        );

        // No pref write occurs before the after-write callback runs.
        assert_eq!(
            0,
            f.mock_external_validation_hash_store_contents
                .stored_hashes_count()
        );

        after_write.expect("an after-write callback")(true);

        assert_eq!(
            2,
            f.mock_external_validation_hash_store_contents
                .stored_hashes_count()
        );
        assert_eq!(
            "atomic mac for: atomic_pref",
            f.mock_external_validation_hash_store_contents
                .get_stored_mac(ATOMIC_PREF)
        );
        assert_eq!(
            "split mac for: split_pref/a",
            f.mock_external_validation_hash_store_contents
                .get_stored_split_mac(SPLIT_PREF, "a")
        );

        // The callbacks write to the contents without going through a store.
        assert_eq!(
            0,
            f.mock_external_validation_pref_hash_store
                .stored_paths_count()
        );
    });
}

#[test]
fn call_filter_serialize_data_callbacks_with_failure() {
    for_each_level(|f| {
        let mut root = dict_from(&[(ATOMIC_PREF, Value::Int(1))]);
        // Only update ATOMIC_PREF.
        f.filter.borrow_mut().filter_update(ATOMIC_PREF);

        let (before_write, after_write) = f.filter.borrow_mut().filter_serialize_data(&mut root);
        before_write.expect("a before-write callback")();

        // The pref was cleared from the external validation store.
        assert_eq!(
            1,
            f.mock_external_validation_hash_store_contents
                .cleared_paths_count()
        );

        after_write.expect("an after-write callback")(false);

        // Expect no writes to the external validation hash store contents.
        assert_eq!(
            0,
            f.mock_external_validation_pref_hash_store
                .stored_paths_count()
        );
        assert_eq!(
            0,
            f.mock_external_validation_hash_store_contents
                .stored_hashes_count()
        );
    });
}

#[test]
fn external_validation_value_changed() {
    for_each_level(|mut f| {
        f.set_contents(ATOMIC_PREF, Value::Int(1234));
        let dict = dict_from(&[
            ("a", Value::String("foo".to_owned())),
            ("b", Value::Int(1234)),
            ("c", Value::Int(56)),
            ("d", Value::Bool(false)),
        ]);
        f.set_contents(SPLIT_PREF, Value::Dict(dict));

        f.mock_external_validation_pref_hash_store
            .set_check_result(ATOMIC_PREF, ValueState::CHANGED_HMAC);
        f.mock_external_validation_pref_hash_store
            .set_check_result(SPLIT_PREF, ValueState::CHANGED_HMAC);
        f.mock_external_validation_pref_hash_store
            .set_invalid_keys_result(SPLIT_PREF, &["a", "c"]);

        f.do_filter_on_load(false);

        assert_eq!(
            test_tracked_prefs().len(),
            f.mock_external_validation_pref_hash_store
                .checked_paths_count()
        );
        assert_eq!(
            2,
            f.mock_external_validation_pref_hash_store
                .stored_paths_count()
        );
        assert_eq!(
            1,
            f.mock_external_validation_pref_hash_store
                .transactions_performed()
        );

        assert_eq!(
            test_tracked_prefs().len(),
            f.validation.recorded_validations_count()
        );

        // Regular validation has no CHANGED prefs.
        assert_eq!(
            test_tracked_prefs().len(),
            f.validation
                .count_validations_of_state(ValueState::UNCHANGED_HMAC)
        );

        // External validation has two CHANGED prefs: ATOMIC_PREF and SPLIT_PREF.
        assert_eq!(
            2,
            f.validation
                .count_external_validations_of_state(ValueState::CHANGED_HMAC)
        );
        assert_eq!(
            test_tracked_prefs().len() - 2,
            f.validation
                .count_external_validations_of_state(ValueState::UNCHANGED_HMAC)
        );
    });
}

#[test]
fn tracked_preference_reset_stored() {
    for_each_level(|mut f| {
        // Only relevant where ENFORCE_ON_LOAD is a real enforcement level.
        if f.level() != TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD {
            return;
        }
        f.set_contents(ATOMIC_PREF, Value::Int(1234));
        assert!(f.pref_store_contents.contains_key(ATOMIC_PREF));
        f.mock_pref_hash_store
            .set_check_result(ATOMIC_PREF, ValueState::CHANGED_HMAC);
        f.do_filter_on_load(true);
        assert!(!f.pref_store_contents.contains_key(ATOMIC_PREF));
        assert_eq!(
            f.pref_store_contents.get(TRACKED_PREFERENCES_RESET),
            Some(&Value::List(vec![Value::String(ATOMIC_PREF.to_owned())]))
        );
    });
}

#[test]
fn tracked_split_preference_reset_stored() {
    for_each_level(|mut f| {
        if f.level() != TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD {
            return;
        }
        let initial = dict_from(&[
            ("a", Value::String("foo".to_owned())),
            ("b", Value::Int(1234)),
            ("c", Value::Int(56)),
            ("d", Value::Bool(false)),
        ]);
        f.set_contents(SPLIT_PREF, Value::Dict(initial));
        assert!(find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF).is_some());

        f.mock_pref_hash_store
            .set_check_result(SPLIT_PREF, ValueState::CHANGED_HMAC);
        f.mock_pref_hash_store
            .set_invalid_keys_result(SPLIT_PREF, &["a", "c"]);

        f.do_filter_on_load(true);

        let Some(Value::List(reset)) = f.pref_store_contents.get(TRACKED_PREFERENCES_RESET) else {
            panic!("the reset list is missing");
        };
        assert_eq!(2, reset.len());
        assert!(reset.contains(&Value::String(format!("{SPLIT_PREF}.a"))));
        assert!(reset.contains(&Value::String(format!("{SPLIT_PREF}.c"))));
    });
}

#[test]
fn cleanup_deprecated_tracked_dictionary() {
    for_each_level(|mut f| {
        // Fake a preference value and stored hash from an old version of Chrome.
        let pref_value = Value::Int(1234);
        set_by_dotted_path(
            &mut f.pref_store_contents,
            DEPRECATED_TRACKED_DICTIONARY_ENTRY,
            Value::Int(1234),
        );
        {
            let mut storage = MockHashStoreContents::new();
            let mut transaction = f
                .mock_pref_hash_store
                .begin_transaction_without_encryptor(&mut storage);
            transaction.store_hmac(DEPRECATED_TRACKED_DICTIONARY_ENTRY, Some(&pref_value));
        }
        assert_eq!(1, f.mock_pref_hash_store.stored_paths_count());

        PrefHashFilter::set_deprecated_prefs_for_testing(&[
            DEPRECATED_TRACKED_DICTIONARY_ENTRY,
            DEPRECATED_UNTRACKED_DICTIONARY,
        ]);

        f.do_filter_on_load(false);

        assert_eq!(0, f.mock_pref_hash_store.stored_paths_count());
        assert!(!f.pref_store_contents.contains_key("dictionary.pref"));
        assert!(!f.pref_store_contents.contains_key("dictionary"));
        PrefHashFilter::set_deprecated_prefs_for_testing(&[]);
    });
}

#[test]
fn record_tracked_preference_reset_count_no_resets() {
    for_each_level(|f| {
        f.filter
            .borrow_mut()
            .maybe_record_tracked_preference_reset_count(&f.pref_store_contents);
        assert_eq!(
            vec![0],
            f.histograms
                .samples("Settings.TrackedPreferenceResets.Count")
        );
    });
}

#[test]
fn record_tracked_preference_reset_count_with_resets() {
    for_each_level(|mut f| {
        // The C++ `Set` of the reset list uses the key as it is, not a path.
        f.pref_store_contents.insert(
            TRACKED_PREFERENCES_RESET.to_owned(),
            Value::List(vec![
                Value::String("path.to.some.pref".to_owned()),
                Value::String("path.to.another.pref".to_owned()),
            ]),
        );
        f.filter
            .borrow_mut()
            .maybe_record_tracked_preference_reset_count(&f.pref_store_contents);
        assert_eq!(
            vec![2],
            f.histograms
                .samples("Settings.TrackedPreferenceResets.Count")
        );
    });
}

#[test]
fn tracked_split_preference_reset_missing_dict() {
    for_each_level(|mut f| {
        if f.level() != TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD {
            return;
        }
        assert!(find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF).is_none());

        f.mock_pref_hash_store
            .set_check_result(SPLIT_PREF, ValueState::CHANGED_HMAC);
        f.mock_pref_hash_store
            .set_invalid_keys_result(SPLIT_PREF, &["z", "a", "c", "k"]);

        // The code runs without crashing.
        f.do_filter_on_load(true);

        // The preference is still missing: it was reset from a non-existent state.
        assert!(find_by_dotted_path(&f.pref_store_contents, SPLIT_PREF).is_none());

        // Since the original value was missing, nothing is stored for it.
        let reset = f.pref_store_contents.get(TRACKED_PREFERENCES_RESET);
        let contains_split = match reset {
            Some(Value::List(list)) => list
                .iter()
                .any(|v| *v == Value::String(SPLIT_PREF.to_owned())),
            _ => false,
        };
        assert!(!contains_split);
    });
}

#[test]
fn metric_logged_once_on_sync_path_feature_disabled() {
    for_each_level(|mut f| {
        // The metric is logged exactly once, from the synchronous
        // FinalizeFilterOnLoad pass.
        f.do_filter_on_load(false);
        // Exactly one sample, with a value of 0 (no resets).
        assert_eq!(
            vec![0],
            f.histograms
                .samples("Settings.TrackedPreferenceResets.Count")
        );
    });
}

#[test]
fn maybe_record_tracked_preference_reset_count_logs_once() {
    for_each_level(|f| {
        f.filter
            .borrow_mut()
            .maybe_record_tracked_preference_reset_count(&f.pref_store_contents);
        // Call a second time: only one sample is recorded.
        f.filter
            .borrow_mut()
            .maybe_record_tracked_preference_reset_count(&f.pref_store_contents);
        assert_eq!(
            vec![0],
            f.histograms
                .samples("Settings.TrackedPreferenceResets.Count")
        );
    });
}
