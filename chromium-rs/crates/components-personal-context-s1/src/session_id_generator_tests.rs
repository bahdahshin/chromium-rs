// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `session_id_generator`, ported from
//! `session_id_generator_unittest.cc`.
//!
//! The generator is one per thread, and each test runs on its own thread. The
//! user prefs are an in-memory store, as `TestingPrefServiceSimple` has. The
//! store is written here, since the one in `components-prefs-s2` is private.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
use components_feature_engagement_s1::session_id::{IdType, SessionID};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;

use crate::personal_context_fetcher::histograms;
use crate::session_id_generator::{RandomGenerator, SessionIdGenerator};

const EXPECTED_ID_PADDING: IdType = 50;
const RESTORED_DIFFERENCE: &str = "Session.ID.RestoredDifference";

/// A user pref store that keeps its values in memory. It is always loaded.
#[derive(Default)]
struct MemoryPrefStore {
    values: RefCell<Dict>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }
    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }
    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }
    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }
    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }
    fn remove_value(&self, key: &str, flags: u32) {
        // Only a value that was there is a change.
        if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
            self.report_value_changed(key, flags);
        }
    }
    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }
    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }
    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }
    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }
    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }
    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }
    fn read_prefs_async(
        &self,
        _error_delegate: Option<
            Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
        >,
    ) {
    }
    fn schedule_pending_lossy_writes(&self) {}
    fn on_store_deletion_from_disk(&self) {}
    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// `TestingPrefServiceSimple`: the user prefs of the test. The registry has
/// the preference of `RegisterPrefs`, registered the way `register_int64_pref`
/// registers it, since the service needs its registry by `Rc`.
fn make_prefs() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    registry.register_preference(
        SessionIdGenerator::get_last_value_pref_name_for_test(),
        Value::String("0".to_owned()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Int64,
    );
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

/// The values that the random generator returns, in order. Each call takes
/// the next value, and a call without one fails, as an `EXPECT_CALL` with
/// `WillOnce` would.
struct ScriptedRandom {
    values: Rc<RefCell<VecDeque<IdType>>>,
}

impl ScriptedRandom {
    fn new(values: &[IdType]) -> Self {
        Self {
            values: Rc::new(RefCell::new(values.iter().copied().collect())),
        }
    }
    fn generator(&self) -> RandomGenerator {
        let values = self.values.clone();
        Box::new(move || {
            values
                .borrow_mut()
                .pop_front()
                .expect("the random generator is called once per expectation")
        })
    }
    /// Whether every expected value was used.
    fn is_exhausted(&self) -> bool {
        self.values.borrow().is_empty()
    }
}

fn write_last_value_to_prefs(prefs: &PrefService, value: i64) {
    prefs.set_int64(
        SessionIdGenerator::get_last_value_pref_name_for_test(),
        value,
    );
}

fn read_last_value_from_prefs(prefs: &PrefService) -> i64 {
    prefs.get_int64(SessionIdGenerator::get_last_value_pref_name_for_test())
}

/// Runs `f` with the generator of this thread, after a shutdown, as the C++
/// fixture does at the start of each test.
fn with_fresh_generator<R>(f: impl FnOnce(&mut SessionIdGenerator) -> R) -> R {
    SessionIdGenerator::with_instance(|generator| {
        generator.shutdown();
        f(generator)
    })
}

fn new_unique() -> IdType {
    SessionIdGenerator::with_instance(|generator| generator.new_unique().id())
}

#[test]
fn should_generate_contiguous_ids() {
    let prefs = make_prefs();
    with_fresh_generator(|generator| generator.init(prefs.clone()));

    let session_id1 = new_unique();
    let session_id2 = new_unique();
    let session_id3 = new_unique();

    assert_eq!(session_id2, session_id1 + 1);
    assert_eq!(session_id3, session_id2 + 1);
    assert_eq!(i64::from(session_id3), read_last_value_from_prefs(&prefs));
}

#[test]
fn should_initialize_with_random_value() {
    let prefs = make_prefs();
    let random = ScriptedRandom::new(&[123]);
    SessionIdGenerator::with_instance(|generator| {
        generator.shutdown();
        generator.set_random_generator_for_test(random.generator());
        generator.init(prefs.clone());
    });
    assert_eq!(new_unique(), 123 + 1 + EXPECTED_ID_PADDING);

    // Mimic a browser restart with cleared prefs.
    SessionIdGenerator::with_instance(|generator| generator.shutdown());
    write_last_value_to_prefs(&prefs, -1);
    let random = ScriptedRandom::new(&[19]);
    SessionIdGenerator::with_instance(|generator| {
        generator.set_random_generator_for_test(random.generator());
        generator.init(prefs.clone());
    });
    assert_eq!(new_unique(), 19 + 1 + EXPECTED_ID_PADDING);
    assert!(random.is_exhausted());
}

#[test]
fn should_corner_cases_in_random_func() {
    let prefs = make_prefs();
    let max = IdType::MAX;

    // Exercise the smallest value in the range.
    let random = ScriptedRandom::new(&[0]);
    SessionIdGenerator::with_instance(|generator| {
        generator.shutdown();
        generator.set_random_generator_for_test(random.generator());
        generator.init(prefs.clone());
    });
    assert_eq!(new_unique(), 1 + EXPECTED_ID_PADDING);
    assert!(random.is_exhausted());

    // Exercise the maximum value in the range.
    let cases: [(IdType, IdType); 4] = [
        // The maximum value.
        (max, 1 + EXPECTED_ID_PADDING),
        // The maximum value minus one.
        (max - 1, 1 + EXPECTED_ID_PADDING),
        // Exactly `EXPECTED_ID_PADDING` less than the maximum value.
        (max - EXPECTED_ID_PADDING, 1),
        // `EXPECTED_ID_PADDING - 1` less than the maximum value: no overflow.
        (max - EXPECTED_ID_PADDING - 1, max),
    ];
    for (random_value, expected) in cases {
        SessionIdGenerator::with_instance(|generator| generator.shutdown());
        write_last_value_to_prefs(&prefs, -1);
        let random = ScriptedRandom::new(&[random_value]);
        SessionIdGenerator::with_instance(|generator| {
            generator.set_random_generator_for_test(random.generator());
            generator.init(prefs.clone());
        });
        assert_eq!(new_unique(), expected, "random value {random_value}");
        assert!(random.is_exhausted());
    }
}

#[test]
fn should_restore_and_pad_last_value_from_prefs() {
    let prefs = make_prefs();
    write_last_value_to_prefs(&prefs, 7);
    with_fresh_generator(|generator| generator.init(prefs.clone()));

    let session_id = new_unique();

    assert_eq!(session_id, 8 + EXPECTED_ID_PADDING);
    assert_eq!(
        read_last_value_from_prefs(&prefs),
        i64::from(8 + EXPECTED_ID_PADDING)
    );
}

#[test]
fn should_handle_overflow_during_generation() {
    let prefs = make_prefs();
    write_last_value_to_prefs(&prefs, i64::from(IdType::MAX - EXPECTED_ID_PADDING - 3));
    with_fresh_generator(|generator| generator.init(prefs.clone()));

    assert_eq!(new_unique(), IdType::MAX - 2);
    assert_eq!(new_unique(), IdType::MAX - 1);
    assert_eq!(new_unique(), IdType::MAX);
    assert_eq!(new_unique(), 1);
}

#[test]
fn should_handle_overflow_during_padding() {
    let prefs = make_prefs();
    write_last_value_to_prefs(&prefs, i64::from(IdType::MAX - 2));
    with_fresh_generator(|generator| generator.init(prefs.clone()));

    assert_eq!(new_unique(), EXPECTED_ID_PADDING + 1);
}

#[test]
fn highest_restored_id() {
    let prefs = make_prefs();
    let histogram = RESTORED_DIFFERENCE;

    // Highest restored ID is lower than the next value.
    let random = ScriptedRandom::new(&[123]);
    SessionIdGenerator::with_instance(|generator| {
        generator.shutdown();
        generator.set_random_generator_for_test(random.generator());
        generator.init(prefs.clone());
    });
    let highest = SessionID::from_serialized_value(123 + EXPECTED_ID_PADDING);
    SessionIdGenerator::with_instance(|generator| generator.set_highest_restored_id(highest));
    assert_eq!(new_unique(), 123 + 1 + EXPECTED_ID_PADDING);
    assert_eq!(histograms().count(histogram, 0), 1);
    assert_eq!(histograms().total(histogram), 1);
    assert!(random.is_exhausted());

    // Highest restored ID is higher than the next value.
    SessionIdGenerator::with_instance(|generator| generator.shutdown());
    write_last_value_to_prefs(&prefs, -1);
    let random = ScriptedRandom::new(&[123]);
    SessionIdGenerator::with_instance(|generator| {
        generator.set_random_generator_for_test(random.generator());
        generator.init(prefs.clone());
    });
    let highest = SessionID::from_serialized_value(200);
    SessionIdGenerator::with_instance(|generator| generator.set_highest_restored_id(highest));
    assert_eq!(new_unique(), 201);
    assert_eq!(histograms().count(histogram, 27), 1);
    assert_eq!(histograms().total(histogram), 2);
    assert!(random.is_exhausted());

    // Highest restored ID is higher than the next value, because it overflowed.
    SessionIdGenerator::with_instance(|generator| generator.shutdown());
    write_last_value_to_prefs(&prefs, -1);
    let random = ScriptedRandom::new(&[123]);
    SessionIdGenerator::with_instance(|generator| {
        generator.set_random_generator_for_test(random.generator());
        generator.init(prefs.clone());
    });
    let very_high_restore = IdType::MAX / 2 + 123 + EXPECTED_ID_PADDING + 2;
    let highest = SessionID::from_serialized_value(very_high_restore);
    SessionIdGenerator::with_instance(|generator| generator.set_highest_restored_id(highest));
    assert_eq!(new_unique(), 123 + 1 + EXPECTED_ID_PADDING);
    assert_eq!(histograms().count(histogram, 0), 2);
    assert_eq!(histograms().total(histogram), 3);
    assert!(random.is_exhausted());
}

#[test]
fn session_id_generator_without_init_should_start_from_one_and_increment() {
    with_fresh_generator(|_| {});
    assert_eq!(new_unique(), 1);
    assert_eq!(new_unique(), 2);
    SessionIdGenerator::with_instance(|generator| generator.shutdown());
}

#[test]
fn register_prefs_registers_an_int64_pref_with_default_zero() {
    // `RegisterPrefs` is not checked by a C++ test. This checks the type and
    // the default that it gives the preference.
    let registry = PrefRegistrySimple::new();
    SessionIdGenerator::register_prefs(&registry);
    let name = SessionIdGenerator::get_last_value_pref_name_for_test();
    assert_eq!(
        registry.registry().get_registered_pref_type(name),
        Some(RegisteredPrefType::Int64)
    );
}
