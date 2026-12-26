// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/pref_names.h` and `.cc`. The
//! constants are the pref paths, with the C++ names in Rust style.

/// The last camera roll access status provided by the phone. The pref stores the
/// number of the `MultideviceFeatureAccessManager::CameraRollAccessStatus` enum.
pub const CAMERA_ROLL_ACCESS_STATUS: &str = "cros.phonehub.camera_roll_access_status";

/// The last notification access status provided by the phone. The pref stores
/// the number of the `MultideviceFeatureAccessManager::AccessStatus` enum.
pub const NOTIFICATION_ACCESS_STATUS: &str = "cros.phonehub.notification_access_status";

/// The last reason for notification access being prohibited. The pref stores the
/// number of the `MultideviceFeatureAccessManager::AccessProhibitedReason` enum.
/// The pref may be left in an undefined state if notification access is not
/// prohibited.
pub const NOTIFICATION_ACCESS_PROHIBITED_REASON: &str =
    "cros.phonehub.notification_access_prohibited_reason";

/// Whether the user has completed onboarding and dismissed the UI before, or has
/// gone through the onboarding process and enabled the feature. The pref name is
/// no longer accurate, as there are several ways the onboarding UI can be hidden.
pub const HIDE_ONBOARDING_UI: &str = "cros.phonehub.has_completed_onboarding_before";

/// Whether the MultideviceSetupStateUpdater is waiting for a verified host in
/// order to enable the Multidevice PhoneHub feature.
pub const IS_AWAITING_VERIFIED_HOST: &str = "cros.phonehub.is_awaiting_verified_host";

/// Whether the notification access setup banner in the PhoneHub UI has been
/// dismissed.
pub const HAS_DISMISSED_SETUP_REQUIRED_UI: &str = "cros.phonehub.has_dismissed_setup_required_ui";

/// Set when observers must be told once, when access has been granted by the
/// phone. It is deprecated once there are no active Phone Hub notification users
/// on M89 (crbug.com/1215559).
pub const NEEDS_ONE_TIME_NOTIFICATION_ACCESS_UPDATE: &str =
    "cros.phonehub.needs_one_time_notification_access_update";

/// The last screen lock status provided by the phone. The pref stores the number
/// of the `ScreenLockManager::LockStatus` enum.
pub const SCREEN_LOCK_STATUS: &str = "cros.phonehub.screen_lock_status";

/// The last recent app information before Eche disconnects. The pref stores the
/// list value of `Notification::AppMetadata`.
pub const RECENT_APPS_HISTORY: &str = "cros.phonehub.recent_apps_history";

/// Whether the phone supports setting up several features at the same time using
/// the FeatureSetupRequest.
pub const FEATURE_SETUP_REQUEST_SUPPORTED: &str = "cros.phonehub.feature_setup_request_supported";

/// The connected phone's manufacturer, used by Phone Hub structured metrics.
pub const PHONE_MANUFACTURER: &str = "cros.phonehub.phone_manufacturer";
/// The connected phone's model.
pub const PHONE_MODEL: &str = "cros.phonehub.phone_model";
/// The connected phone's locale.
pub const PHONE_LOCALE: &str = "cros.phonehub.phone_locale";
/// The connected phone's pseudonymous id.
pub const PHONE_PSEUDONYMOUS_ID: &str = "cros.phonehub.phone_pseudonymous_id";
/// The connected phone's Android version.
pub const PHONE_ANDROID_VERSION: &str = "cros.phonehub.phone_android_version";
/// The connected phone's GMS Core version.
pub const PHONE_GMS_CORE_VERSION: &str = "cros.phonehub.phone_gms_core_version";
/// The connected phone's ambient APK version.
pub const PHONE_AMBIENT_APK_VERSION: &str = "cros.phonehub.phone_ambient_apk_version";
/// The connected phone's profile type.
pub const PHONE_PROFILE_TYPE: &str = "cros.phonehub.phone_profile_type";
/// When the connected phone's information was last updated.
pub const PHONE_INFO_LAST_UPDATED_TIME: &str = "cros.phonehub.phone_info_last_updated_time";
/// The Chromebook's pseudonymous id.
pub const CHROMEBOOK_PSEUDONYMOUS_ID: &str = "cros.phonehub.chromebook_pseudonymous_id";
/// The date when the pseudonymous id was last rotated.
pub const PSEUDONYMOUS_ID_ROTATION_DATE: &str = "cros.phonehub.pseudonymous_id_rotation_date";
