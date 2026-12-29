// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the `PrefHashFilterEncryptedTest` tests of
//! `pref_hash_filter_unittest.cc`, with the same inputs and expected values.
//!
//! The C++ tests with `if (GetParam() != ENFORCE_ON_LOAD) return;` have no
//! assertions for `NO_ENFORCEMENT`, so they are written once for
//! `ENFORCE_ON_LOAD`. The others run for both enforcement levels.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::value::{Dict, List, Value};
use chromium_mojom::services::preferences::public::mojom::preferences::{
    TrackedPreferenceMetadata, TrackedPreferenceMetadata_EnforcementLevel as Level,
    TrackedPreferenceMetadata_PrefTrackingStrategy as PrefStrategy,
    TrackedPreferenceMetadata_ValueType as ValueType,
};
use chromium_mojom::services::preferences::public::mojom::tracked_preference_validation_delegate::TrackedPreferenceValidationDelegate_ValueState as ValueState;
use components_prefs_s1::dotted_path::{find_by_dotted_path, set_by_dotted_path};
use components_prefs_s1::pref_observer::PrefObserver;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;

use super::fixture::*;
use crate::interceptable_pref_filter::InterceptablePrefFilter;
use crate::pref_names::{
    PREFERENCE_RESET_TIME, SCHEDULE_TO_FLUSH_TO_DISK, TRACKED_PREFERENCES_RESET,
};

const ENFORCE: Level = Level::ENFORCE_ON_LOAD;
const SCHEDULE: &str = SCHEDULE_TO_FLUSH_TO_DISK;
const RESET_LIST: &str = TRACKED_PREFERENCES_RESET;
const RESET_TIME: &str = PREFERENCE_RESET_TIME;
const RESETS_METRIC: &str = "Settings.TrackedPreferenceResets.Count";

/// `MockPrefService`: a PrefService with the given preferences registered
/// with their default values.
fn service(prefs: &[(&str, Value)]) -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    for (name, default) in prefs {
        registry.register_preference(name, default.clone(), 0, RegisteredPrefType::Other);
    }
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

fn string(value: &str) -> Value {
    Value::String(value.to_owned())
}

/// `MockPrefService::ClearPref`: records the paths whose value is gone after a
/// change. A `ClearPref` is the only change that leaves no value.
#[derive(Default)]
struct ClearRecorder {
    cleared: RefCell<BTreeSet<String>>,
}

impl ClearRecorder {
    /// Observes all the preferences of `service`.
    fn attach(service: &Rc<PrefService>) -> Rc<Self> {
        let recorder = Rc::new(Self::default());
        service.add_pref_observer_all_prefs(recorder.clone() as Rc<dyn PrefObserver>);
        recorder
    }

    fn was_cleared(&self, path: &str) -> bool {
        self.cleared.borrow().contains(path)
    }
}

impl PrefObserver for ClearRecorder {
    fn on_service_destroyed(&self, _service: &dyn Any) {}

    fn on_preference_changed(&self, service: &dyn Any, pref_name: &str) {
        if let Some(service) = service.downcast_ref::<PrefService>() {
            if service.get_user_pref_value(pref_name).is_none() {
                self.cleared.borrow_mut().insert(pref_name.to_owned());
            }
        }
    }
}

/// `HistogramTester::ExpectUniqueSample`.
fn expect_unique_sample(f: &Fixture, name: &str, sample: i64) {
    f.expect_total_count(name, 1);
    f.expect_bucket_count(name, sample, 1);
}

/// The dictionary at `path` in the contents of `f`.
fn dict_at(f: &Fixture, path: &str) -> Dict {
    match find_by_dotted_path(&f.pref_store_contents, path) {
        Some(Value::Dict(dict)) => dict.clone(),
        other => panic!("{path} is not a dictionary: {other:?}"),
    }
}

/// The callback of `SetOnDeferredRevalidationCompleteForTesting`, with a flag
/// that says whether it ran.
fn on_revalidation_complete(f: &Fixture) -> Rc<Cell<bool>> {
    let ran = Rc::new(Cell::new(false));
    let flag = Rc::clone(&ran);
    f.filter
        .borrow_mut()
        .set_on_deferred_revalidation_complete_for_testing(Box::new(move || flag.set(true)));
    ran
}

/// Guards `ClearRecorder`: a `ClearPref` is seen, and a `SetString` is not.
#[test]
fn clear_recorder_sees_only_clears() {
    let svc = service(&[(SPLIT_PREF, string("value"))]);
    let recorder = ClearRecorder::attach(&svc);
    svc.set_string(SPLIT_PREF, "changed");
    assert!(!recorder.was_cleared(SPLIT_PREF));
    svc.clear_pref(SPLIT_PREF);
    assert!(recorder.was_cleared(SPLIT_PREF));
}

#[test]
fn fallback_path_in_filter_serialize_data() {
    for level in ENFORCEMENT_LEVELS {
        let f = Fixture::build(level, true, Some(OsCryptMode::Sync), None);
        f.filter.borrow_mut().filter_update(ATOMIC_PREF);
        let mut root = Dict::new();
        root.insert(ATOMIC_PREF.to_owned(), string("value"));
        let done = Rc::new(Cell::new(false));
        let flag = Rc::clone(&done);
        f.mock_pref_hash_store
            .set_transaction_completion_callback(Box::new(move || flag.set(true)));
        let _callbacks = f.filter.borrow_mut().filter_serialize_data(&mut root);
        f.task_queue.run_until_idle();
        assert!(done.get());
        assert!(f.mock_pref_hash_store.store_encrypted_hash_called());
        assert_eq!(
            test_tracked_prefs().len(),
            f.mock_pref_hash_store.stored_paths_count()
        );
    }
}

#[test]
fn posts_deferred_task_only_when_feature_enabled() {
    for level in ENFORCEMENT_LEVELS {
        // 1. The feature is off: the callback runs during FilterOnLoad.
        {
            let mut f = Fixture::build(level, false, Some(OsCryptMode::Async), None);
            f.set_live_pref_service(service(&[
                (SCHEDULE, string("0")),
                (RESET_LIST, Value::List(Vec::new())),
            ]));
            let ran = on_revalidation_complete(&f);
            f.do_filter_on_load(false);
            assert!(ran.get());
        }

        // 2. The feature is on: the callback runs only after the encryptor
        // arrives, which is a task of the queue.
        {
            let mut f = Fixture::build(level, true, Some(OsCryptMode::Async), None);
            f.set_live_pref_service(service(&[
                (SCHEDULE, string("0")),
                (RESET_LIST, Value::List(Vec::new())),
            ]));
            let ran = on_revalidation_complete(&f);
            f.start_filter_on_load(false);
            assert!(!ran.get());
            f.task_queue.run_until_idle();
            assert!(ran.get());
        }
    }
}

#[test]
fn deferred_revalidation_resets_if_value_changed() {
    let mut f = Fixture::build(ENFORCE, true, Some(OsCryptMode::Async), None);
    let svc = service(&[
        (ATOMIC_PREF, string("")),
        (SCHEDULE, string("0")),
        (RESET_LIST, Value::List(Vec::new())),
        (RESET_TIME, string("0")),
    ]);
    f.set_live_pref_service(svc.clone());

    f.set_contents(ATOMIC_PREF, string("value_at_load"));
    f.mock_pref_hash_store
        .set_check_result(ATOMIC_PREF, ValueState::UNCHANGED_HMAC);
    f.start_filter_on_load(false);

    svc.set_string(ATOMIC_PREF, "value_changed_in_browser");

    let ran = on_revalidation_complete(&f);
    f.mock_pref_hash_store.clear_test_state();
    // The async pass finds an invalid encrypted MAC.
    f.mock_pref_hash_store
        .set_check_result(ATOMIC_PREF, ValueState::CHANGED_ENCRYPTED);
    f.task_queue.run_until_idle();

    assert!(ran.get());
    assert!(svc.get_user_pref_value(ATOMIC_PREF).is_none());
}

#[test]
fn deferred_revalidation_resets_if_value_cleared() {
    let mut f = Fixture::build(ENFORCE, true, Some(OsCryptMode::Async), None);
    let svc = service(&[
        (ATOMIC_PREF, string("")),
        (SCHEDULE, string("0")),
        (RESET_LIST, Value::List(Vec::new())),
        (RESET_TIME, string("0")),
    ]);
    f.set_live_pref_service(svc.clone());

    f.set_contents(ATOMIC_PREF, string("value_at_load"));
    f.mock_pref_hash_store
        .set_check_result(ATOMIC_PREF, ValueState::UNCHANGED_HMAC);
    f.start_filter_on_load(false);
    svc.clear_pref(ATOMIC_PREF);

    let ran = on_revalidation_complete(&f);
    f.mock_pref_hash_store.clear_test_state();
    f.mock_pref_hash_store
        .set_check_result(ATOMIC_PREF, ValueState::CHANGED_ENCRYPTED);
    f.task_queue.run_until_idle();

    assert!(ran.get());
    // This means the pref should have been cleared (again).
    assert!(svc.get_user_pref_value(ATOMIC_PREF).is_none());
}

#[test]
fn deferred_revalidation_resets_split_pref_partially() {
    let mut f = Fixture::build(ENFORCE, true, Some(OsCryptMode::Async), None);
    let svc = service(&[
        (SPLIT_PREF, Value::Dict(Dict::new())),
        (SCHEDULE, string("0")),
        (RESET_TIME, string("0")),
        (RESET_LIST, Value::List(Vec::new())),
    ]);
    let recorder = ClearRecorder::attach(&svc);
    f.set_live_pref_service(svc.clone());

    // 1. The initial state has a good and a bad key. The live PrefService has
    // the same state.
    let mut initial = Dict::new();
    initial.insert("good_key".to_owned(), string("good_value"));
    initial.insert("bad_key".to_owned(), string("bad_value"));
    f.set_contents(SPLIT_PREF, Value::Dict(initial.clone()));
    svc.set(SPLIT_PREF, Value::Dict(initial));

    // 2. The synchronous pass: all HMACs are valid.
    f.mock_pref_hash_store
        .set_check_result(SPLIT_PREF, ValueState::UNCHANGED_HMAC);

    // 3. The synchronous load schedules the deferred task.
    f.start_filter_on_load(false);
    assert!(!recorder.was_cleared(SPLIT_PREF));

    // 4. The asynchronous pass finds an invalid encrypted hash for bad_key.
    f.mock_pref_hash_store
        .set_check_result(SPLIT_PREF, ValueState::CHANGED_ENCRYPTED);
    f.mock_pref_hash_store
        .set_invalid_keys_result(SPLIT_PREF, &["bad_key"]);

    // 5. Run the deferred task.
    let ran = on_revalidation_complete(&f);
    f.task_queue.run_until_idle();
    assert!(ran.get());

    // 6. The whole pref is not cleared, and the corrected dictionary is live.
    assert!(!recorder.was_cleared(SPLIT_PREF));
    let final_dict = svc.get_dict(SPLIT_PREF);
    assert!(final_dict.contains_key("good_key"));
    assert!(!final_dict.contains_key("bad_key"));
    assert_eq!(1, final_dict.len());
}

#[test]
fn metric_logged_once_on_deferred_path() {
    for level in ENFORCEMENT_LEVELS {
        let mut f = Fixture::build(level, true, Some(OsCryptMode::Async), None);
        f.set_live_pref_service(service(&[
            (SCHEDULE, string("0")),
            (RESET_LIST, Value::List(Vec::new())),
            (RESET_TIME, string("0")),
        ]));
        // FinalizeFilterOnLoad posts the deferred task, but does not log the
        // metric.
        let ran = on_revalidation_complete(&f);
        f.start_filter_on_load(false);
        f.task_queue.run_until_idle();
        assert!(ran.get());
        // We expect exactly one sample, with a value of 0 (no resets).
        expect_unique_sample(&f, RESETS_METRIC, 0);
    }
}

#[test]
fn reset_split_pref_then_deferred_validation() {
    let mut f = Fixture::build(ENFORCE, true, Some(OsCryptMode::Async), None);
    f.set_live_pref_service(service(&[
        (SPLIT_PREF, Value::Dict(Dict::new())),
        (SCHEDULE, string("0")),
        (RESET_LIST, Value::List(Vec::new())),
        (RESET_TIME, string("0")),
    ]));

    let mut tampered = Dict::new();
    tampered.insert(
        "some_invalid_key".to_owned(),
        string("this_is_the_tampered_value"),
    );
    f.set_contents(SPLIT_PREF, Value::Dict(tampered));
    // The unencrypted hash is invalid for the same key.
    f.mock_pref_hash_store
        .set_check_result(SPLIT_PREF, ValueState::CHANGED_HMAC);
    f.mock_pref_hash_store
        .set_invalid_keys_result(SPLIT_PREF, &["some_invalid_key"]);

    let ran = on_revalidation_complete(&f);
    // The synchronous reset, which also schedules the deferred task.
    f.start_filter_on_load(true);
    // The invalid key is removed at once, leaving an empty dictionary.
    assert!(dict_at(&f, SPLIT_PREF).is_empty());

    // The encrypted hash of the same preference is also invalid.
    f.mock_pref_hash_store.clear_test_state();
    f.mock_pref_hash_store
        .set_check_result(SPLIT_PREF, ValueState::CHANGED_HMAC);
    f.task_queue.run_until_idle();
    assert!(ran.get());

    // The already reset paths are skipped by the deferred task, so the store is
    // not checked for SPLIT_PREF.
    assert_eq!(0, f.mock_pref_hash_store.checked_paths_count());
    assert!(dict_at(&f, SPLIT_PREF).is_empty());
}

#[test]
fn deferred_reset_overwrites_existing_reset_list_in_pref_service() {
    let mut f = Fixture::build(ENFORCE, true, Some(OsCryptMode::Async), None);
    let svc = service(&[
        (ATOMIC_PREF, string("")),
        (RESET_LIST, Value::List(Vec::new())),
        (SCHEDULE, string("0")),
        (RESET_TIME, string("0")),
    ]);
    f.set_live_pref_service(svc.clone());

    f.set_contents(ATOMIC_PREF, string("value_at_load"));
    svc.set_string(ATOMIC_PREF, "value_at_load");
    // The live reset list has a stale entry, which the contents at load do not.
    svc.set_list(RESET_LIST, vec![string("existing.stale.pref")]);
    f.set_contents(RESET_LIST, Value::List(Vec::new()));

    f.mock_pref_hash_store
        .set_check_result(ATOMIC_PREF, ValueState::UNCHANGED_HMAC);
    f.start_filter_on_load(false);
    assert_eq!(1, svc.get_list(RESET_LIST).len());

    f.mock_pref_hash_store
        .set_check_result(ATOMIC_PREF, ValueState::CHANGED_ENCRYPTED);
    let ran = on_revalidation_complete(&f);
    f.task_queue.run_until_idle();
    assert!(ran.get());

    assert!(svc.get_string(ATOMIC_PREF).is_empty());
    let final_list: List = svc.get_list(RESET_LIST);
    assert_eq!(vec![string(ATOMIC_PREF)], final_list);
}

/// Resets from the synchronous pass are carried into the deferred pass, so
/// that they are combined with the resets of the deferred pass.
#[test]
fn sync_and_deferred_resets_are_combined() {
    let mut f = Fixture::build(ENFORCE, true, Some(OsCryptMode::Async), None);
    let svc = service(&[
        (ATOMIC_PREF, string("")),
        (ATOMIC_PREF2, string("")),
        (RESET_LIST, Value::List(Vec::new())),
        (SCHEDULE, string("0")),
        (RESET_TIME, string("0")),
    ]);
    f.set_live_pref_service(svc.clone());

    f.set_contents(ATOMIC_PREF, string("value_at_load"));
    f.set_contents(ATOMIC_PREF2, string("value_at_load2"));
    f.set_contents("untracked_pref", string("untracked"));
    svc.set_string(ATOMIC_PREF2, "value_at_load2");

    // ATOMIC_PREF is reset by the synchronous pass.
    f.mock_pref_hash_store
        .set_check_result(ATOMIC_PREF, ValueState::CHANGED_HMAC);
    f.mock_pref_hash_store
        .set_check_result(ATOMIC_PREF2, ValueState::UNCHANGED_HMAC);
    f.start_filter_on_load(true);

    // ATOMIC_PREF2 is reset by the deferred pass.
    f.mock_pref_hash_store
        .set_check_result(ATOMIC_PREF2, ValueState::CHANGED_ENCRYPTED);
    let ran = on_revalidation_complete(&f);
    f.task_queue.run_until_idle();
    assert!(ran.get());

    let final_list: List = svc.get_list(RESET_LIST);
    assert_eq!(vec![string(ATOMIC_PREF), string(ATOMIC_PREF2)], final_list);
    expect_unique_sample(&f, RESETS_METRIC, 2);
}

#[test]
fn sync_reset_is_patched_to_live_pref_service_when_flag_off() {
    let mut f = Fixture::build(ENFORCE, false, Some(OsCryptMode::Async), None);
    let svc = service(&[
        (ATOMIC_PREF, string("")),
        (RESET_LIST, Value::List(Vec::new())),
        (SCHEDULE, string("0")),
        (RESET_TIME, string("0")),
    ]);
    f.set_live_pref_service(svc.clone());

    f.set_contents(ATOMIC_PREF, string("value_at_load"));
    f.mock_pref_hash_store
        .set_check_result(ATOMIC_PREF, ValueState::CHANGED_HMAC);

    // The live reset list is empty before the load.
    assert!(svc.get_list(RESET_LIST).is_empty());
    f.do_filter_on_load(true);

    // The reset list of the live PrefService is set by a task.
    let final_list: List = svc.get_list(RESET_LIST);
    assert_eq!(vec![string(ATOMIC_PREF)], final_list);
}

#[test]
fn deferred_validation_type_mismatch() {
    let custom = vec![TrackedPreferenceMetadata {
        reporting_id: 0,
        name: ATOMIC_PREF.to_owned(),
        enforcement_level: ENFORCE,
        strategy: PrefStrategy::ATOMIC,
        value_type: ValueType::PERSONAL,
    }];
    let mut f = Fixture::build(ENFORCE, true, Some(OsCryptMode::Async), Some(custom));
    f.set_live_pref_service(service(&[
        // The preference is an integer in the registry.
        (ATOMIC_PREF, Value::Int(0)),
        (SCHEDULE, string("0")),
        (RESET_TIME, string("0")),
        (RESET_LIST, Value::List(Vec::new())),
    ]));

    // The contents have a string, which is a type mismatch.
    f.set_contents(ATOMIC_PREF, string("invalid_type"));
    f.mock_pref_hash_store
        .set_check_result(ATOMIC_PREF, ValueState::UNCHANGED_HMAC);
    f.start_filter_on_load(false);

    let ran = on_revalidation_complete(&f);
    f.mock_pref_hash_store.clear_test_state();
    f.task_queue.run_until_idle();
    assert!(ran.get());

    assert_eq!(0, f.mock_pref_hash_store.checked_paths_count());
    expect_unique_sample(
        &f,
        "Settings.TrackedPreferences.TypeMismatch.Combination.IntegerToString",
        0,
    );
}

/// `DefinedTypeMismatchTestCase`: a tracked preference, its registered type
/// and the type of the value in the contents.
struct TypeMismatchCase {
    reporting_id: u64,
    name: &'static str,
    registered: Registered,
    mismatch_is_list: bool,
}

#[derive(Clone, Copy)]
enum Registered {
    Boolean,
    Integer,
    String,
    List,
    Dictionary,
}

impl Registered {
    fn default_value(self) -> Value {
        match self {
            Self::Boolean => Value::Bool(false),
            Self::Integer => Value::Int(0),
            Self::String => string(""),
            Self::List => Value::List(Vec::new()),
            Self::Dictionary => Value::Dict(Dict::new()),
        }
    }

    /// `GetValueTypeStringForTest`.
    fn type_name(self) -> &'static str {
        match self {
            Self::Boolean => "Boolean",
            Self::Integer => "Integer",
            Self::String => "String",
            Self::List => "List",
            Self::Dictionary => "Dictionary",
        }
    }
}

/// `GetTypeMismatchTestCases()`, in the order of the C++ table. All of them are
/// atomic preferences, and their mismatch is a dictionary or a list.
fn type_mismatch_cases() -> Vec<TypeMismatchCase> {
    use Registered::*;
    let case = |reporting_id, name, registered, mismatch_is_list| TypeMismatchCase {
        reporting_id,
        name,
        registered,
        mismatch_is_list,
    };
    vec![
        case(0, "browser.show_home_button", Boolean, false),
        case(1, "homepage_is_newtabpage", Boolean, false),
        case(2, "homepage", String, false),
        case(3, "session.restore_on_startup", Integer, false),
        case(4, "session.startup_urls", List, false),
        case(6, "google.services.last_syncing_username", String, false),
        case(7, "search_provider_overrides", List, false),
        case(11, "pinned_tabs", List, false),
        case(
            14,
            "default_search_provider_data.template_url_data",
            Dictionary,
            true,
        ),
        case(15, "profile.preference_reset_time", String, false),
        case(18, "safebrowsing.incidents_sent", Dictionary, true),
        case(23, "google.services.account_id", String, false),
        case(29, "media.storage_id_salt", String, false),
        case(32, "media.cdm.origin_data", Dictionary, true),
        case(33, "google.services.last_signed_in_username", String, false),
        case(34, "enterprise_signin.policy_recovery_token", String, false),
        case(35, "extensions.ui.developer_mode", Boolean, false),
        case(
            36,
            "preference_reset_schedule_to_flush_to_disk",
            String,
            false,
        ),
        case(37, "extensions.install.init_list", List, false),
        case(38, "extensions.install.init_provider_name", String, false),
    ]
}

#[test]
fn detects_and_logs_mismatch_all_prefs() {
    for case in type_mismatch_cases() {
        // The filter is built for this preference alone, with the feature on.
        let custom = vec![TrackedPreferenceMetadata {
            reporting_id: case.reporting_id,
            name: case.name.to_owned(),
            enforcement_level: ENFORCE,
            strategy: PrefStrategy::ATOMIC,
            value_type: ValueType::IMPERSONAL,
        }];
        let mut f = Fixture::build(ENFORCE, true, Some(OsCryptMode::Async), Some(custom));
        let svc = service(&[
            (case.name, case.registered.default_value()),
            (SCHEDULE, string("0")),
            (RESET_TIME, string("0")),
            (RESET_LIST, Value::List(Vec::new())),
        ]);
        f.set_live_pref_service(svc);

        let (mismatch, mismatch_name) = if case.mismatch_is_list {
            (Value::List(Vec::new()), "List")
        } else {
            (Value::Dict(Dict::new()), "Dictionary")
        };
        set_by_dotted_path(&mut f.pref_store_contents, case.name, mismatch);
        f.mock_pref_hash_store
            .set_check_result(case.name, ValueState::UNCHANGED_HMAC);
        f.start_filter_on_load(false);

        f.mock_pref_hash_store.clear_test_state();
        let ran = on_revalidation_complete(&f);
        f.task_queue.run_until_idle();
        assert!(ran.get());

        // The type mismatch skips the validation of the value.
        assert_eq!(0, f.mock_pref_hash_store.checked_paths_count());
        let combo = format!(
            "Settings.TrackedPreferences.TypeMismatch.Combination.{}To{}",
            case.registered.type_name(),
            mismatch_name
        );
        expect_unique_sample(&f, &combo, case.reporting_id as i64);
    }
}

#[test]
fn migrated_paths_initialized_during_deferred_revalidation() {
    for level in ENFORCEMENT_LEVELS {
        let mut f = Fixture::build(level, true, Some(OsCryptMode::Async), None);
        f.set_live_pref_service(service(&[
            (SCHEDULE, string("0")),
            (RESET_LIST, Value::List(Vec::new())),
            (RESET_TIME, string("0")),
            (ATOMIC_PREF, string("0")),
        ]));
        f.filter
            .borrow_mut()
            .set_migrated_paths(&[ATOMIC_PREF.to_owned()]);

        f.set_contents(ATOMIC_PREF, string("migrated_value"));
        f.mock_pref_hash_store
            .set_check_result(ATOMIC_PREF, ValueState::UNCHANGED_ENCRYPTED);

        let ran = on_revalidation_complete(&f);
        f.start_filter_on_load(false);
        f.task_queue.run_until_idle();
        assert!(ran.get());

        // OnNewValue stored the encrypted hash of the migrated preference.
        assert!(f.mock_pref_hash_store.store_encrypted_hash_called());
    }
}
