// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/timezone/timezone_util.{h,cc}`.
//!
//! The C++ reads `CrosSettings::Get()` and `TimezoneSettings::GetInstance()`
//! from process-wide singletons. Here the caller passes them in: the
//! [`CrosSettings`] and a `&mut dyn TimezoneSettings`.

use ash_constants_s2::ash_pref_names::{
    RESOLVE_TIMEZONE_BY_GEOLOCATION_METHOD, SIGNIN_SCREEN_TIMEZONE,
    SYSTEM_TIMEZONE_AUTOMATIC_DETECTION_POLICY, USER_TIMEZONE,
};
use chromeos_ash_s22::timezone_settings::TimezoneSettings;
use chromeos_ash_s36::cros_settings::CrosSettings;
use chromeos_ash_s36::cros_settings_names::{K_SYSTEM_TIMEZONE, K_SYSTEM_TIMEZONE_POLICY};
use chromium_proto::components::policy::proto::chrome_device_policy::SystemTimezoneProto_AutomaticTimezoneDetectionType as DetectionType;
use components_prefs_s2::pref_service::PrefService;
use components_user_manager_s1::user::User;
use components_user_manager_s1::user_type::UserType;

/// `CanSetSystemTimezoneFromManagedGuestSession`.
fn can_set_system_timezone_from_managed_guest_session(local_state: &PrefService) -> bool {
    let automatic_detection_policy =
        local_state.get_integer(SYSTEM_TIMEZONE_AUTOMATIC_DETECTION_POLICY);
    automatic_detection_policy == DetectionType::DISABLED.0
        || automatic_detection_policy == DetectionType::USERS_DECIDE.0
}

/// `ash::system::CanSetSystemTimezone(local_state, user)`.
pub fn can_set_system_timezone(local_state: &PrefService, user: &User) -> bool {
    if !user.is_logged_in() {
        return false;
    }
    match user.get_type() {
        UserType::Regular
        | UserType::KioskChromeApp
        | UserType::KioskWebApp
        | UserType::KioskIwa
        | UserType::KioskArcvmApp
        | UserType::Child => true,
        UserType::Guest => false,
        UserType::PublicAccount => can_set_system_timezone_from_managed_guest_session(local_state),
    }
}

/// `ash::system::SetSystemTimezone(local_state, user, timezone)`.
///
/// `settings` is `TimezoneSettings::GetInstance()` of the C++ code. The user
/// is a reference here, so the C++ `DCHECK(user)` has no counterpart.
pub fn set_system_timezone(
    local_state: &PrefService,
    user: &User,
    timezone: &str,
    settings: &mut dyn TimezoneSettings,
) -> bool {
    if !can_set_system_timezone(local_state, user) {
        return false;
    }
    let timezone_id: Vec<u16> = timezone.encode_utf16().collect();
    settings.set_timezone_from_id(&timezone_id);
    true
}

/// `ash::system::SetSystemAndSigninScreenTimezone(local_state, timezone)`.
pub fn set_system_and_signin_screen_timezone(
    local_state: &PrefService,
    timezone: &str,
    cros_settings: &CrosSettings,
    settings: &mut dyn TimezoneSettings,
) {
    if timezone.is_empty() {
        return;
    }
    local_state.set_string(SIGNIN_SCREEN_TIMEZONE, timezone);
    let current_timezone_id = cros_settings
        .get_string(K_SYSTEM_TIMEZONE)
        .unwrap_or_default();
    if current_timezone_id != timezone {
        let timezone_id: Vec<u16> = timezone.encode_utf16().collect();
        settings.set_timezone_from_id(&timezone_id);
    }
}

/// `ash::system::IsTimezonePrefsManaged(local_state, pref_name)`.
///
/// # Panics
///
/// Panics when the automatic detection policy has a value that the
/// `SystemTimezoneProto` does not have.
pub fn is_timezone_prefs_managed(
    local_state: &PrefService,
    cros_settings: &CrosSettings,
    pref_name: &str,
) -> bool {
    debug_assert!(
        pref_name == K_SYSTEM_TIMEZONE
            || pref_name == USER_TIMEZONE
            || pref_name == RESOLVE_TIMEZONE_BY_GEOLOCATION_METHOD
    );
    if cros_settings
        .get_string(K_SYSTEM_TIMEZONE_POLICY)
        .is_some_and(|policy_timezone| !policy_timezone.is_empty())
    {
        return true;
    }
    // System timezone preference is managed only if kSystemTimezonePolicy
    // present, which we checked above.
    //
    // kSystemTimezoneAutomaticDetectionPolicy (see below) controls only user
    // time zone preference, and user time zone resolve preference.
    if pref_name == K_SYSTEM_TIMEZONE {
        return false;
    }
    if !local_state.is_managed_preference(SYSTEM_TIMEZONE_AUTOMATIC_DETECTION_POLICY) {
        return false;
    }
    let resolve_policy_value = local_state.get_integer(SYSTEM_TIMEZONE_AUTOMATIC_DETECTION_POLICY);
    if resolve_policy_value == DetectionType::USERS_DECIDE.0 {
        false
    } else if resolve_policy_value == DetectionType::DISABLED.0 {
        // This only disables resolving.
        pref_name == RESOLVE_TIMEZONE_BY_GEOLOCATION_METHOD
    } else if resolve_policy_value == DetectionType::IP_ONLY.0
        || resolve_policy_value == DetectionType::SEND_WIFI_ACCESS_POINTS.0
        || resolve_policy_value == DetectionType::SEND_ALL_LOCATION_INFO.0
    {
        true
    } else {
        // NOTREACHED(): an unknown policy value.
        panic!("Unrecognized policy value: {resolve_policy_value}");
    }
}
