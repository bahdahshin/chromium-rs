// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the tests of `components/metrics/demographics/user_demographics_unittest.cc`
//! that use the preference fixture, plus the `UserDemographicsResult` tests
//! that the inline module of the parent already has.
//!
//! The C++ fixture uses one `TestingPrefServiceSyncable` for both Local State
//! and the profile prefs. Here one `PrefService` with an in-memory user store
//! plays both roles, and `MetricsStateManager::RegisterPrefs` is the registration
//! of the Local State offset that `BirthYearOffsetState` makes, on a
//! `PrefRegistry`.
//!
//! The C++ `base::Time::FromString("22 Jul 2019 00:00:00 UDT")` does not parse
//! the zone "UDT", so the time is read as local time. The tests use the UTC
//! local zone, which gives the instant 2019-07-22 00:00:00 UTC.
//!
//! The ChromeOS tests run the `_for` functions with `chromeos` set to true.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use chromium_proto::third_party::metrics_proto::user_demographics::UserDemographicsProto_Gender;
use components_metrics_s1::birth_year_offset_state::BirthYearOffsetState;
use components_metrics_s1::metrics_pref_names::prefs;
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use google_apis_common_s1::time_util::UtcLocalTimeZone;

use super::{
    clear_demographics_prefs_for, get_user_noised_birth_year_and_gender_from_prefs_for,
    register_demographics_profile_prefs_on, UserDemographicsResult, UserDemographicsStatus,
    SYNC_DEMOGRAPHICS_BIRTH_YEAR_PATH, SYNC_DEMOGRAPHICS_GENDER_PATH, SYNC_DEMOGRAPHICS_PREF_NAME,
    SYNC_OS_DEMOGRAPHICS_PREF_NAME,
};

use UserDemographicsProto_Gender as Gender;

/// `GetNowTime()`: 22 Jul 2019 00:00:00 UTC, in seconds since the Unix epoch.
fn get_now_time() -> Time {
    Time::from_time_t(1_563_753_600)
}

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

/// `MetricsStateManager::RegisterPrefs`: the Local State pref of the birth
/// year offset, which `BirthYearOffsetState::register_prefs` registers on the
/// simple registry.
fn register_local_state_prefs(registry: &PrefRegistry) {
    registry.register_preference(
        prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET,
        Value::Int(BirthYearOffsetState::UNSET_VALUE),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
}

/// The fixture of the C++ `UserDemographicsPrefsTest`. Local State and the
/// profile prefs are the same service here.
struct Fixture {
    pref_service: Rc<PrefService>,
}

impl Fixture {
    fn new() -> Self {
        let registry = Rc::new(PrefRegistry::new());
        register_local_state_prefs(&registry);
        register_demographics_profile_prefs_on(&registry, false);
        Self::with_registry(registry)
    }

    /// The same fixture for a ChromeOS build, where the OS pref is registered.
    fn new_chromeos() -> Self {
        let registry = Rc::new(PrefRegistry::new());
        register_local_state_prefs(&registry);
        register_demographics_profile_prefs_on(&registry, true);
        Self::with_registry(registry)
    }

    fn with_registry(registry: Rc<PrefRegistry>) -> Self {
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        Self {
            pref_service: factory.create(registry),
        }
    }

    fn local_state(&self) -> &PrefService {
        &self.pref_service
    }

    fn profile_prefs(&self) -> &PrefService {
        &self.pref_service
    }

    /// `SetDemographics`: the synced demographics pref.
    fn set_demographics(&self, birth_year: i32, gender: Gender) {
        self.set_demographics_impl(SYNC_DEMOGRAPHICS_PREF_NAME, birth_year, gender);
    }

    /// `SetOsDemographics`: the ChromeOS demographics pref.
    fn set_os_demographics(&self, birth_year: i32, gender: Gender) {
        self.set_demographics_impl(SYNC_OS_DEMOGRAPHICS_PREF_NAME, birth_year, gender);
    }

    fn set_demographics_impl(&self, pref_name: &str, birth_year: i32, gender: Gender) {
        let mut dict = Dict::new();
        dict.insert(
            SYNC_DEMOGRAPHICS_BIRTH_YEAR_PATH.to_string(),
            Value::Int(birth_year),
        );
        dict.insert(
            SYNC_DEMOGRAPHICS_GENDER_PATH.to_string(),
            Value::Int(gender.0),
        );
        self.profile_prefs().set_dict(pref_name, dict);
    }

    /// `GetUserNoisedBirthYearAndGenderFromPrefs` on the Linux branch.
    fn noised(&self) -> UserDemographicsResult {
        get_user_noised_birth_year_and_gender_from_prefs_for(
            get_now_time(),
            self.local_state(),
            self.profile_prefs(),
            &UtcLocalTimeZone,
            false,
        )
    }

    /// The same call on the ChromeOS branch.
    fn noised_chromeos(&self) -> UserDemographicsResult {
        get_user_noised_birth_year_and_gender_from_prefs_for(
            get_now_time(),
            self.local_state(),
            self.profile_prefs(),
            &UtcLocalTimeZone,
            true,
        )
    }
}

#[test]
fn suppresses_demographics_when_birth_year_offset_unset() {
    let fx = Fixture::new();
    let user_demographics_birth_year = 1983;
    let user_demographics_gender = Gender::GENDER_MALE;

    // Set user demographic prefs without populating a birth-year offset in
    // Local State. GetUserNoisedBirthYearAndGenderFromPrefs() must fail closed
    // rather than lazily rolling an offset.
    fx.set_demographics(user_demographics_birth_year, user_demographics_gender);

    {
        let demographics_result = fx.noised();
        assert!(!demographics_result.is_success());
        assert_eq!(
            UserDemographicsStatus::BirthYearOffsetUnavailable,
            demographics_result.status()
        );
        assert!(!fx
            .local_state()
            .has_pref_path(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET));
    }

    // Once MetricsStateManager populates a valid offset in Local State, a read
    // returns the expected noised birth year.
    const OFFSET: i32 = -1;
    fx.local_state()
        .set_integer(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET, OFFSET);
    {
        let demographics_result = fx.noised();
        assert!(demographics_result.is_success());
        assert_eq!(user_demographics_gender, demographics_result.value().gender);
        assert_eq!(
            user_demographics_birth_year + OFFSET,
            demographics_result.value().birth_year
        );
    }
}

#[test]
fn suppresses_os_demographics_when_birth_year_offset_unset() {
    let fx = Fixture::new_chromeos();
    let user_demographics_birth_year = 1983;
    let user_demographics_gender = Gender::GENDER_MALE;

    fx.set_os_demographics(user_demographics_birth_year, user_demographics_gender);

    {
        let demographics_result = fx.noised_chromeos();
        assert!(!demographics_result.is_success());
        assert_eq!(
            UserDemographicsStatus::BirthYearOffsetUnavailable,
            demographics_result.status()
        );
        assert!(!fx
            .local_state()
            .has_pref_path(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET));
    }

    const OFFSET: i32 = 1;
    fx.local_state()
        .set_integer(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET, OFFSET);
    {
        let demographics_result = fx.noised_chromeos();
        assert!(demographics_result.is_success());
        assert_eq!(user_demographics_gender, demographics_result.value().gender);
        assert_eq!(
            user_demographics_birth_year + OFFSET,
            demographics_result.value().birth_year
        );
    }
}

#[test]
fn read_and_clear_user_demographic_preferences() {
    let fx = Fixture::new();
    // Set birth-year noise offset in Local State (as MetricsStateManager does).
    fx.local_state()
        .set_integer(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET, 2);

    // Verify demographic prefs are not available when there is nothing set.
    assert!(!fx.noised().is_success());

    // Set demographic prefs directly from the pref service interface because
    // demographic prefs will only be set on the server-side. The SyncPrefs
    // interface cannot set demographic prefs.
    fx.set_demographics(1983, Gender::GENDER_FEMALE);

    // Verify that demographics are provided.
    assert!(fx.noised().is_success());

    clear_demographics_prefs_for(fx.profile_prefs(), false);

    // Verify that demographics are not provided and kSyncDemographics is
    // cleared. Note that we retain the birth-year offset. If the user resumes
    // syncing, causing these prefs to be recreated, we don't want them to start
    // reporting a different randomized birth year as this could narrow down or
    // even reveal their true birth year.
    assert!(!fx.noised().is_success());
    assert!(!fx
        .profile_prefs()
        .has_pref_path(SYNC_DEMOGRAPHICS_PREF_NAME));
    assert!(fx
        .local_state()
        .has_pref_path(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET));
}

#[test]
fn suppresses_demographics_when_birth_year_offset_unavailable() {
    let fx = Fixture::new();
    fx.local_state().set_integer(
        prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET,
        BirthYearOffsetState::UNAVAILABLE_VALUE,
    );

    // Eligible demographics: must return kBirthYearOffsetUnavailable and must
    // leave the unavailable sentinel untouched.
    fx.set_demographics(1983, Gender::GENDER_FEMALE);
    {
        let result = fx.noised();
        assert!(!result.is_success());
        assert_eq!(
            UserDemographicsStatus::BirthYearOffsetUnavailable,
            result.status()
        );
        assert_eq!(
            BirthYearOffsetState::UNAVAILABLE_VALUE,
            fx.local_state()
                .get_integer(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET)
        );
    }

    // Ineligible demographics (minor / non-binary gender) and null `now`: must
    // still return kBirthYearOffsetUnavailable so the status cannot act as an
    // eligibility side-channel.
    fx.set_demographics(2015, Gender::GENDER_CUSTOM_OR_OTHER);
    {
        let result = fx.noised();
        assert_eq!(
            UserDemographicsStatus::BirthYearOffsetUnavailable,
            result.status()
        );
    }
    {
        let result = get_user_noised_birth_year_and_gender_from_prefs_for(
            Time::default(),
            fx.local_state(),
            fx.profile_prefs(),
            &UtcLocalTimeZone,
            false,
        );
        assert_eq!(
            UserDemographicsStatus::BirthYearOffsetUnavailable,
            result.status()
        );
    }
}

#[test]
fn chrome_os_ash() {
    let fx = Fixture::new_chromeos();
    // Verify demographic prefs are not available when there is nothing set.
    assert!(!fx.noised_chromeos().is_success());

    // Set OS demographic prefs directly within the pref service interface.
    fx.set_os_demographics(1983, Gender::GENDER_FEMALE);

    // Set birth year noise offset in the UserPrefs.
    fx.local_state()
        .set_integer(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET, 2);

    // Verify that demographics are provided.
    assert!(fx.noised_chromeos().is_success());

    assert!(!fx
        .profile_prefs()
        .has_pref_path(SYNC_DEMOGRAPHICS_PREF_NAME));
    assert!(fx
        .profile_prefs()
        .has_pref_path(SYNC_OS_DEMOGRAPHICS_PREF_NAME));
    assert!(fx
        .local_state()
        .has_pref_path(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET));
}

/// `DemographicsTestParam`, the parameter of the C++ parameterized test.
struct DemographicsTestParam {
    birth_year: i32,
    birth_year_offset: i32,
    gender: Gender,
    status: UserDemographicsStatus,
}

/// The cases of `INSTANTIATE_TEST_SUITE_P(All, ...)`. A case with
/// `UserDemographicsStatus::Success` must give the noised birth year and gender.
const DEMOGRAPHICS_CASES: [DemographicsTestParam; 10] = [
    // Test where birth year should not be provided because |birth_year| + 2 > 1998.
    DemographicsTestParam {
        birth_year: 1997,
        birth_year_offset: 2,
        gender: Gender::GENDER_FEMALE,
        status: UserDemographicsStatus::IneligibleDemographicsData,
    },
    // Test where birth year should not be provided because |birth_year| - 2 > 1998.
    DemographicsTestParam {
        birth_year: 2001,
        birth_year_offset: -2,
        gender: Gender::GENDER_FEMALE,
        status: UserDemographicsStatus::IneligibleDemographicsData,
    },
    // Test where birth year should not be provided because age of user is
    // |kUserDemographicsMaxAge| + 1, which is over the max age.
    DemographicsTestParam {
        birth_year: 1933,
        birth_year_offset: 0,
        gender: Gender::GENDER_FEMALE,
        status: UserDemographicsStatus::IneligibleDemographicsData,
    },
    // Test where gender should not be provided because it has a low population
    // that can have their privacy compromised because of high entropy.
    DemographicsTestParam {
        birth_year: 1986,
        birth_year_offset: 0,
        gender: Gender::GENDER_CUSTOM_OR_OTHER,
        status: UserDemographicsStatus::IneligibleDemographicsData,
    },
    // Test where birth year can be provided because |birth_year| + 2 == 1998.
    DemographicsTestParam {
        birth_year: 1996,
        birth_year_offset: 2,
        gender: Gender::GENDER_FEMALE,
        status: UserDemographicsStatus::Success,
    },
    // Test where birth year can be provided because |birth_year| - 2 == 1998.
    DemographicsTestParam {
        birth_year: 2000,
        birth_year_offset: -2,
        gender: Gender::GENDER_MALE,
        status: UserDemographicsStatus::Success,
    },
    // Test where birth year can be provided because |birth_year| + 2 < 1998.
    DemographicsTestParam {
        birth_year: 1995,
        birth_year_offset: 2,
        gender: Gender::GENDER_FEMALE,
        status: UserDemographicsStatus::Success,
    },
    // Test where birth year can be provided because |birth_year| - 2 < 1998.
    DemographicsTestParam {
        birth_year: 1999,
        birth_year_offset: -2,
        gender: Gender::GENDER_MALE,
        status: UserDemographicsStatus::Success,
    },
    // Test where gender can be provided because it is part of a large
    // population with a low entropy.
    DemographicsTestParam {
        birth_year: 1986,
        birth_year_offset: 0,
        gender: Gender::GENDER_FEMALE,
        status: UserDemographicsStatus::Success,
    },
    // Test where gender can be provided because it is part of a large
    // population with a low entropy.
    DemographicsTestParam {
        birth_year: 1986,
        birth_year_offset: 0,
        gender: Gender::GENDER_MALE,
        status: UserDemographicsStatus::Success,
    },
];

/// `ReadDemographics_OffsetIsNotRandom`, run for each case of the C++
/// `INSTANTIATE_TEST_SUITE_P`.
#[test]
fn read_demographics_offset_is_not_random() {
    for (index, param) in DEMOGRAPHICS_CASES.iter().enumerate() {
        let fx = Fixture::new();

        // Set user demographic prefs.
        fx.set_demographics(param.birth_year, param.gender);

        // Set birth year noise offset to not have it randomized.
        fx.local_state().set_integer(
            prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET,
            param.birth_year_offset,
        );

        // Verify provided demographics for the different parameterized cases.
        let demographics_result = fx.noised();
        if param.status == UserDemographicsStatus::Success {
            assert!(demographics_result.is_success(), "case {index}");
            assert_eq!(
                param.birth_year + param.birth_year_offset,
                demographics_result.value().birth_year,
                "case {index}"
            );
            assert_eq!(
                param.gender,
                demographics_result.value().gender,
                "case {index}"
            );
        } else {
            assert!(!demographics_result.is_success(), "case {index}");
            assert_eq!(param.status, demographics_result.status(), "case {index}");
        }
    }
}
