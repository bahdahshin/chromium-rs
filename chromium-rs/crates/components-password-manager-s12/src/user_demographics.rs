// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/demographics/user_demographics.{h,cc}`.

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use chromium_proto::third_party::metrics_proto::user_demographics::UserDemographicsProto_Gender;
use components_metrics_s1::birth_year_offset_state::BirthYearOffsetState;
use components_metrics_s1::metrics_pref_names::prefs;
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::pref_registry::{RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_registry_syncable::{
    SYNCABLE_OS_PRIORITY_PREF, SYNCABLE_PRIORITY_PREF,
};
use components_prefs_s2::pref_service::PrefService;
use google_apis_common_s1::time_util::{explode, LocalTimeZone};

/// Default value for user gender when no value has been set.
pub const USER_DEMOGRAPHICS_GENDER_DEFAULT_VALUE: i32 = -1;

/// Default value for user gender enum when no value has been set.
pub const USER_DEMOGRAPHIC_GENDER_DEFAULT_ENUM_VALUE: UserDemographicsProto_Gender =
    UserDemographicsProto_Gender::GENDER_UNKNOWN;

/// Default value for user birth year when no value has been set.
pub const USER_DEMOGRAPHICS_BIRTH_YEAR_DEFAULT_VALUE: i32 = -1;

/// Minimal user age in years to provide demographics for.
pub const USER_DEMOGRAPHICS_MIN_AGE_IN_YEARS: i64 = 20;

/// Max user age to provide demographics for.
pub const USER_DEMOGRAPHICS_MAX_AGE_IN_YEARS: i64 = 85;

/// Whether the port follows the ChromeOS Ash branch of the preprocessor
/// conditions. The functions below take the flag as an argument, so both
/// branches can be run; this constant gives the value for the default
/// functions, which is the Linux value.
pub const BUILD_IS_CHROMEOS: bool = false;

/// Root dictionary pref that stores the user's birth year and gender that are
/// provided by the sync server. Non-ChromeOS name.
pub const SYNC_DEMOGRAPHICS_PREF_NAME: &str = "sync.demographics";

/// ChromeOS-only syncable OS-level priority pref.
pub const SYNC_OS_DEMOGRAPHICS_PREF_NAME: &str = "sync.os_demographics";

/// Deprecated pref, deleted from profile prefs.
pub const DEPRECATED_DEMOGRAPHICS_BIRTH_YEAR_OFFSET_PREF_NAME: &str =
    "sync.demographics_birth_year_offset";

/// Path inside the demographics dict: the self-reported birth year.
pub const SYNC_DEMOGRAPHICS_BIRTH_YEAR_PATH: &str = "birth_year";

/// Path inside the demographics dict: the self-reported gender, encoded with
/// the `UserDemographicsProto` `Gender` enum.
pub const SYNC_DEMOGRAPHICS_GENDER_PATH: &str = "gender";

/// Container of user demographics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UserDemographics {
    pub birth_year: i32,
    pub gender: UserDemographicsProto_Gender,
}

impl Default for UserDemographics {
    /// The C++ default: birth year 0 and `Gender_MIN`.
    fn default() -> Self {
        Self {
            birth_year: 0,
            gender: UserDemographicsProto_Gender::GENDER_UNKNOWN,
        }
    }
}

/// Status of providing user demographics. The numeric values are logged to
/// UMA and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserDemographicsStatus {
    /// Could get the user's noised birth year and gender.
    Success = 0,
    /// Sync is not enabled.
    SyncNotEnabled = 1,
    /// Birth year or gender is missing or not eligible.
    IneligibleDemographicsData = 2,
    /// Could not get the time needed to compute the user's age.
    CannotGetTime = 3,
    /// More than one Profile for the browser.
    MoreThanOneProfile = 4,
    /// No sync service for the loaded Profile.
    NoSyncService = 5,
    /// The birth-year noise offset is unavailable for the current client ID.
    BirthYearOffsetUnavailable = 6,
}

impl UserDemographicsStatus {
    /// `kMaxValue`, the upper boundary of the enum.
    pub const MAX_VALUE: Self = Self::BirthYearOffsetUnavailable;
}

/// Holds either valid demographics data or an error status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UserDemographicsResult {
    value: UserDemographics,
    status: UserDemographicsStatus,
}

impl UserDemographicsResult {
    /// Builds a result that has user demographics and the `Success` status.
    pub fn for_value(value: UserDemographics) -> Self {
        Self::new(value, UserDemographicsStatus::Success)
    }

    /// Builds a result that has only default values and a status other than
    /// `Success`.
    pub fn for_status(status: UserDemographicsStatus) -> Self {
        debug_assert!(status != UserDemographicsStatus::Success);
        Self::new(UserDemographics::default(), status)
    }

    fn new(value: UserDemographics, status: UserDemographicsStatus) -> Self {
        Self { value, status }
    }

    /// Whether demographics could be retrieved.
    pub fn is_success(&self) -> bool {
        self.status == UserDemographicsStatus::Success
    }

    /// The status of the result.
    pub fn status(&self) -> UserDemographicsStatus {
        self.status
    }

    /// The value. It has data when `status()` is `Success`.
    pub fn value(&self) -> &UserDemographics {
        &self.value
    }
}

/// Gets the demographics dict. On ChromeOS the OS-level pref is used when it
/// is set.
fn get_demographics_dict(profile_prefs: &PrefService, chromeos: bool) -> Dict {
    if chromeos && profile_prefs.has_pref_path(SYNC_OS_DEMOGRAPHICS_PREF_NAME) {
        return profile_prefs.get_dict(SYNC_OS_DEMOGRAPHICS_PREF_NAME);
    }
    profile_prefs.get_dict(SYNC_DEMOGRAPHICS_PREF_NAME)
}

/// Whether the synced user has an eligible birth year, once the noise offset
/// is added. Ages are computed at year granularity in `zone`.
fn has_eligible_birth_year(
    now: Time,
    user_birth_year: i32,
    offset: i32,
    zone: &dyn LocalTimeZone,
) -> bool {
    // Compute user age.
    let exploded_now = explode(now, Some(zone));
    // Sums are done in 64 bits, so this cannot overflow.
    let user_age = i64::from(exploded_now.year) - (i64::from(user_birth_year) + i64::from(offset));
    // A population that is too old is too small to be anonymous.
    if user_age > USER_DEMOGRAPHICS_MAX_AGE_IN_YEARS {
        return false;
    }
    // Use > rather than >= to keep a year of margin, since only the year of
    // the birth date is known.
    user_age > USER_DEMOGRAPHICS_MIN_AGE_IN_YEARS
}

/// The birth year from the synced dict, if it is an integer.
fn get_user_birth_year(demographics: &Dict) -> Option<i32> {
    demographics
        .get(SYNC_DEMOGRAPHICS_BIRTH_YEAR_PATH)
        .and_then(|value| value.as_int())
}

/// The gender from the synced dict. Only female and male are eligible.
fn get_user_gender(demographics: &Dict) -> Option<UserDemographicsProto_Gender> {
    let gender_int = demographics
        .get(SYNC_DEMOGRAPHICS_GENDER_PATH)
        .and_then(|value| value.as_int())?;
    let gender = UserDemographicsProto_Gender(gender_int);
    if !gender_is_valid(gender) {
        return None;
    }
    if gender != UserDemographicsProto_Gender::GENDER_FEMALE
        && gender != UserDemographicsProto_Gender::GENDER_MALE
    {
        return None;
    }
    Some(gender)
}

/// `UserDemographicsProto_Gender_IsValid`.
fn gender_is_valid(gender: UserDemographicsProto_Gender) -> bool {
    matches!(gender.0, 0..=3)
}

/// Registers the profile preferences that persist the demographics exposed by
/// [`get_user_noised_birth_year_and_gender_from_prefs`].
pub fn register_demographics_profile_prefs(registry: &PrefRegistrySimple) {
    register_demographics_profile_prefs_for(registry, BUILD_IS_CHROMEOS);
}

/// [`register_demographics_profile_prefs`] with the platform as an argument.
pub fn register_demographics_profile_prefs_for(registry: &PrefRegistrySimple, chromeos: bool) {
    register_demographics_profile_prefs_on(registry.registry(), chromeos);
}

/// [`register_demographics_profile_prefs_for`] on a [`PrefRegistry`], which is
/// the registry that a `PrefService` is built with. The simple registry
/// registers each pref with the same type and flags.
pub fn register_demographics_profile_prefs_on(registry: &PrefRegistry, chromeos: bool) {
    if chromeos {
        registry.register_preference(
            SYNC_OS_DEMOGRAPHICS_PREF_NAME,
            Value::Dict(Dict::new()),
            SYNCABLE_OS_PRIORITY_PREF,
            RegisteredPrefType::Other,
        );
    }
    registry.register_preference(
        SYNC_DEMOGRAPHICS_PREF_NAME,
        Value::Dict(Dict::new()),
        SYNCABLE_PRIORITY_PREF,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        DEPRECATED_DEMOGRAPHICS_BIRTH_YEAR_OFFSET_PREF_NAME,
        Value::Int(BirthYearOffsetState::UNSET_VALUE),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
}

/// Clears the profile's demographics prefs that hold user data. The internal
/// birth-year offset in Local State is kept, so that a valid noise value stays
/// the same for the same client ID.
pub fn clear_demographics_prefs(profile_prefs: &PrefService) {
    clear_demographics_prefs_for(profile_prefs, BUILD_IS_CHROMEOS);
}

/// [`clear_demographics_prefs`] with the platform as an argument.
pub fn clear_demographics_prefs_for(profile_prefs: &PrefService, chromeos: bool) {
    profile_prefs.clear_pref(SYNC_DEMOGRAPHICS_PREF_NAME);
    if chromeos {
        profile_prefs.clear_pref(SYNC_OS_DEMOGRAPHICS_PREF_NAME);
    }
}

/// Gets the synced user's birth year and gender from `profile_prefs`, and the
/// noise offset from `local_state`. Returns an error status with no value when
/// the offset is unavailable or unset, or the demographics cannot be provided.
/// Never changes the offset in `local_state`. `now` must be the current time,
/// and `zone` the local time zone used to compute the age.
pub fn get_user_noised_birth_year_and_gender_from_prefs(
    now: Time,
    local_state: &PrefService,
    profile_prefs: &PrefService,
    zone: &dyn LocalTimeZone,
) -> UserDemographicsResult {
    get_user_noised_birth_year_and_gender_from_prefs_for(
        now,
        local_state,
        profile_prefs,
        zone,
        BUILD_IS_CHROMEOS,
    )
}

/// [`get_user_noised_birth_year_and_gender_from_prefs`] with the platform as an
/// argument.
pub fn get_user_noised_birth_year_and_gender_from_prefs_for(
    now: Time,
    local_state: &PrefService,
    profile_prefs: &PrefService,
    zone: &dyn LocalTimeZone,
    chromeos: bool,
) -> UserDemographicsResult {
    // Suppress demographics before reading `now` or `profile_prefs` when the
    // offset is unavailable or not yet set, so this status cannot reveal
    // eligibility.
    let offset = local_state.get_integer(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET);
    if offset == BirthYearOffsetState::UNSET_VALUE
        || offset == BirthYearOffsetState::UNAVAILABLE_VALUE
    {
        return UserDemographicsResult::for_status(
            UserDemographicsStatus::BirthYearOffsetUnavailable,
        );
    }

    // The now time may be missing.
    if now.is_null() {
        return UserDemographicsResult::for_status(UserDemographicsStatus::CannotGetTime);
    }

    // Only one error status is used when demographics are ineligible.
    let demographics = get_demographics_dict(profile_prefs, chromeos);

    let Some(birth_year) = get_user_birth_year(&demographics) else {
        return UserDemographicsResult::for_status(
            UserDemographicsStatus::IneligibleDemographicsData,
        );
    };

    let Some(gender) = get_user_gender(&demographics) else {
        return UserDemographicsResult::for_status(
            UserDemographicsStatus::IneligibleDemographicsData,
        );
    };

    // Clear the deprecated profile pref, then check that the noised birth year
    // is eligible.
    profile_prefs.clear_pref(DEPRECATED_DEMOGRAPHICS_BIRTH_YEAR_OFFSET_PREF_NAME);
    if !has_eligible_birth_year(now, birth_year, offset, zone) {
        return UserDemographicsResult::for_status(
            UserDemographicsStatus::IneligibleDemographicsData,
        );
    }

    // The sum is in range, because the age check above passed.
    let Ok(noised_birth_year) = i32::try_from(i64::from(birth_year) + i64::from(offset)) else {
        return UserDemographicsResult::for_status(
            UserDemographicsStatus::IneligibleDemographicsData,
        );
    };

    UserDemographicsResult::for_value(UserDemographics {
        birth_year: noised_birth_year,
        gender,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_demographics_result_for_value() {
        let user_birth_year = 1982;
        let user_gender = UserDemographicsProto_Gender::GENDER_MALE;
        let result = UserDemographicsResult::for_value(UserDemographics {
            birth_year: user_birth_year,
            gender: user_gender,
        });
        assert!(result.is_success());
        assert_eq!(UserDemographicsStatus::Success, result.status());
        assert_eq!(user_birth_year, result.value().birth_year);
        assert_eq!(user_gender, result.value().gender);
    }

    #[test]
    fn user_demographics_result_for_status() {
        let error_status = UserDemographicsStatus::IneligibleDemographicsData;
        let result = UserDemographicsResult::for_status(error_status);
        assert!(!result.is_success());
        assert_eq!(error_status, result.status());
    }

    #[test]
    fn gender_enum_values_match_proto() {
        assert_eq!(0, UserDemographicsProto_Gender::GENDER_UNKNOWN.0);
        assert_eq!(1, UserDemographicsProto_Gender::GENDER_MALE.0);
        assert_eq!(2, UserDemographicsProto_Gender::GENDER_FEMALE.0);
        assert_eq!(3, UserDemographicsProto_Gender::GENDER_CUSTOM_OR_OTHER.0);
        assert!(!gender_is_valid(UserDemographicsProto_Gender(4)));
    }
}

#[cfg(test)]
mod prefs_tests;
