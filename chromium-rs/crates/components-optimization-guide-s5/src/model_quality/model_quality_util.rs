// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_quality/model_quality_util`.
//!
//! The C++ calls `base::Time::Now()`, `base::RandBytes`, `base::RandIntInclusive`,
//! `base::FastHash` (CityHash64 on 64-bit systems) and ICU date formatting. These
//! are taken from the caller as [`ModelQualityEnvironment`], so that the
//! functions can be tested with a clock that moves and fixed random numbers.

use chromium_base::time::Time;
use components_optimization_guide_s4::mqls_feature_registry::FeatureCase;
use components_prefs_s2::pref_service::PrefService;

use crate::model_quality::model_quality_prefs::localstate::MODEL_QUALITY_LOGGING_CLIENT_ID;

/// The operating system and library calls of `model_quality_util.cc`.
pub trait ModelQualityEnvironment {
    /// `base::Time::Now()`.
    fn now(&self) -> Time;

    /// `base::FastHash(data)`. The C++ returns `size_t`; the caller casts it to
    /// `int64_t`, as the C++ does.
    fn fast_hash(&self, data: &[u8]) -> u64;

    /// `base::RandBytes`: fills `out` with random bytes.
    fn rand_bytes(&self, out: &mut [u8]);

    /// `base::RandIntInclusive(min, max)`.
    fn rand_int_inclusive(&self, min: i32, max: i32) -> i32;

    /// The `YYYY-MM-DD` string of `ts` in GMT, which the C++ builds with ICU
    /// (`YMD::Short()` in GMT, `en-US`). This default computes the calendar
    /// date directly, so that no ICU is needed.
    fn format_day_gmt(&self, ts: Time) -> String {
        format_ymd_gmt(ts.to_time_t())
    }
}

/// Formats the calendar date of a Unix time as `YYYY-MM-DD` in GMT.
fn format_ymd_gmt(unix_secs: i64) -> String {
    // Howard Hinnant's civil-from-days algorithm.
    let days = unix_secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `kGlicShift`. The value is in `model_quality_service.proto`, under
/// `MQLSClientIdReservation`.
const GLIC_SHIFT: i64 = 1002;

/// The field number of the `feature` oneof, `static_cast<int>(feature)`.
fn feature_shift(feature: FeatureCase) -> i64 {
    // The C++ `static_cast<int>` of a proto enum is the field number.
    i64::from(feature.0 as i32)
}

/// `GenerateAndStoreClientId`.
fn generate_and_store_client_id(
    env: &dyn ModelQualityEnvironment,
    pref_service: &PrefService,
) -> i64 {
    let mut bytes = [0u8; 8];
    env.rand_bytes(&mut bytes);
    let mut client_id = i64::from_ne_bytes(bytes);
    if client_id == 0 {
        // Reassign client_id to a non-zero number.
        client_id = i64::from(env.rand_int_inclusive(1, 10_000));
    }
    pref_service.set_int64(MODEL_QUALITY_LOGGING_CLIENT_ID, client_id);
    client_id
}

/// `ShiftAndHash`.
fn shift_and_hash(env: &dyn ModelQualityEnvironment, client_id: i64, shift: i64, day: Time) -> i64 {
    // The sum wraps on overflow.
    let shifted = client_id.wrapping_add(shift).to_string();
    let mut data = shifted.into_bytes();
    data.extend_from_slice(env.format_day_gmt(day).as_bytes());
    // `size_t` is 64 bits here, so the cast keeps every bit.
    env.fast_hash(&data) as i64
}

/// `GetOrCreateModelQualityClientId(int shift, PrefService*)`.
fn get_or_create_with_shift(
    env: &dyn ModelQualityEnvironment,
    shift: i64,
    pref_service: Option<&PrefService>,
) -> i64 {
    let Some(pref_service) = pref_service else {
        return 0;
    };
    let mut client_id = pref_service.get_int64(MODEL_QUALITY_LOGGING_CLIENT_ID);
    if client_id == 0 {
        client_id = generate_and_store_client_id(env, pref_service);
        pref_service.set_int64(MODEL_QUALITY_LOGGING_CLIENT_ID, client_id);
    }

    // Hash the client id with the date so that it changes every day for every
    // feature.
    shift_and_hash(env, client_id, shift, env.now())
}

/// `GetHashedModelQualityClientId`: the client id for `feature` on `day`.
pub fn get_hashed_model_quality_client_id(
    env: &dyn ModelQualityEnvironment,
    feature: FeatureCase,
    day: Time,
    client_id: i64,
) -> i64 {
    shift_and_hash(env, client_id, feature_shift(feature), day)
}

/// `GetOrCreateModelQualityClientId(FeatureCase, PrefService*)`: creates a new
/// client id if none is stored in `pref_service`. Returns a different ID for
/// each `feature`, and for each day. Returns 0 when there is no pref service.
pub fn get_or_create_model_quality_client_id(
    env: &dyn ModelQualityEnvironment,
    feature: FeatureCase,
    pref_service: Option<&PrefService>,
) -> i64 {
    get_or_create_with_shift(env, feature_shift(feature), pref_service)
}

/// `GetOrCreateGlicModelQualityClientId`: the client id for the glic API, as a
/// decimal string.
pub fn get_or_create_glic_model_quality_client_id(
    env: &dyn ModelQualityEnvironment,
    pref_service: Option<&PrefService>,
) -> String {
    get_or_create_with_shift(env, GLIC_SHIFT, pref_service).to_string()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::time::TimeDelta;
    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, LOSSY_PREF};
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromium_base::value::Dict;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;

    use super::*;

    /// A clock that the test moves, and a random source with a fixed sequence.
    /// The hash is FNV-1a, a stand-in for CityHash64 that is only used here,
    /// and the tests check only that values differ.
    struct TestEnvironment {
        now: Cell<Time>,
        random_state: Cell<u64>,
    }

    impl TestEnvironment {
        fn new() -> Self {
            Self {
                now: Cell::new(Time::from_time_t(1_767_225_600)),
                random_state: Cell::new(0x9e37_79b9_7f4a_7c15),
            }
        }

        fn advance_clock(&self, delta: TimeDelta) {
            self.now.set(self.now.get() + delta);
        }

        fn next_random(&self) -> u64 {
            // xorshift64.
            let mut x = self.random_state.get();
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.random_state.set(x);
            x
        }
    }

    impl ModelQualityEnvironment for TestEnvironment {
        fn now(&self) -> Time {
            self.now.get()
        }

        fn fast_hash(&self, data: &[u8]) -> u64 {
            data.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
                (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
            })
        }

        fn rand_bytes(&self, out: &mut [u8]) {
            for chunk in out.chunks_mut(8) {
                let bytes = self.next_random().to_ne_bytes();
                let len = chunk.len();
                chunk.copy_from_slice(&bytes[..len]);
            }
        }

        fn rand_int_inclusive(&self, min: i32, max: i32) -> i32 {
            let span = i64::from(max) - i64::from(min) + 1;
            let offset =
                i64::try_from(self.next_random() % u64::try_from(span).unwrap_or(1)).unwrap_or(0);
            i32::try_from(i64::from(min) + offset).unwrap_or(min)
        }
    }

    /// A user pref store that keeps its values in memory, as
    /// `TestingPrefServiceSimple` does in C++. The fixture in `components-prefs-s2`
    /// is only for that crate's tests.
    #[derive(Default)]
    struct InMemoryPrefStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for InMemoryPrefStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for InMemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
        }

        fn remove_value(&self, key: &str, _flags: u32) {
            remove_by_dotted_path(&mut self.values.borrow_mut(), key);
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

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

        fn report_sub_values_changed(
            &self,
            _key: &str,
            _paths: &BTreeSet<Vec<String>>,
            _flags: u32,
        ) {
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, _prefix: &str) {}
    }

    impl PersistentPrefStore for InMemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// `ModelQualityUtilTest::SetUp`: the local state pref is registered as an
    /// int64 pref with the default 0.
    fn make_pref_service() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            MODEL_QUALITY_LOGGING_CLIENT_ID,
            Value::String("0".to_owned()),
            LOSSY_PREF,
            RegisteredPrefType::Int64,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(InMemoryPrefStore::default())));
        factory.create(registry)
    }

    #[test]
    fn get_model_quality_client_id() {
        let env = TestEnvironment::new();
        let service = make_pref_service();
        let pref = Some(service.as_ref());
        let compose_client_id = get_or_create_model_quality_client_id(&env, FeatureCase(3), pref);
        let wallpaper_search_client_id =
            get_or_create_model_quality_client_id(&env, FeatureCase(5), pref);
        let history_answer_client_id =
            get_or_create_model_quality_client_id(&env, FeatureCase(8), pref);
        assert_ne!(compose_client_id, wallpaper_search_client_id);
        assert_ne!(wallpaper_search_client_id, history_answer_client_id);
        assert_ne!(history_answer_client_id, compose_client_id);

        // Advance clock by more than one day to check that the client ids are
        // different.
        env.advance_clock(TimeDelta::from_secs(2 * 86_400));
        let new_compose_client_id =
            get_or_create_model_quality_client_id(&env, FeatureCase(3), pref);
        assert_ne!(compose_client_id, new_compose_client_id);
    }

    #[test]
    fn get_glic_model_quality_client_id() {
        let env = TestEnvironment::new();
        let service = make_pref_service();
        let pref = Some(service.as_ref());
        let compose_client_id = get_or_create_model_quality_client_id(&env, FeatureCase(3), pref);
        let glic_client_id = get_or_create_glic_model_quality_client_id(&env, pref);

        assert_ne!("", glic_client_id);
        // Just checking against compose but the glic id should be different from ids
        // of all other features.
        assert_ne!(compose_client_id.to_string(), glic_client_id);
    }
}
