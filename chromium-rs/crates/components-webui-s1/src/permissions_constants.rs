// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants of the permissions component, `components/permissions/
//! constants.{h,cc}`. Each has the C++ name without its `k` prefix, in capitals.

use chromium_base::time::TimeDelta;

/// `permissions::kChooserBluetoothOverviewURL`.
pub const CHOOSER_BLUETOOTH_OVERVIEW_URL: &str = "https://support.google.com/chrome?p=bluetooth";

/// `permissions::kEmbeddedContentHelpCenterURL`.
pub const EMBEDDED_CONTENT_HELP_CENTER_URL: &str =
    "https://support.google.com/chrome/?p=embedded_content";

/// `permissions::kPermissionsPromptSurveyPromptDispositionKey`.
pub const PERMISSIONS_PROMPT_SURVEY_PROMPT_DISPOSITION_KEY: &str = "PromptDisposition";

/// `permissions::kPermissionsPromptSurveyPromptDispositionReasonKey`.
pub const PERMISSIONS_PROMPT_SURVEY_PROMPT_DISPOSITION_REASON_KEY: &str = "PromptDispositionReason";

/// `permissions::kPermissionsPromptSurveyActionKey`.
pub const PERMISSIONS_PROMPT_SURVEY_ACTION_KEY: &str = "Action";

/// `permissions::kPermissionsPromptSurveyRequestTypeKey`.
pub const PERMISSIONS_PROMPT_SURVEY_REQUEST_TYPE_KEY: &str = "RequestType";

/// `permissions::kPermissionsPromptSurveyDisplayTimeKey`.
pub const PERMISSIONS_PROMPT_SURVEY_DISPLAY_TIME_KEY: &str = "SurveyDisplayTime";

/// `permissions::kPermissionPromptSurveyOneTimePromptsDecidedBucketKey`.
pub const PERMISSION_PROMPT_SURVEY_ONE_TIME_PROMPTS_DECIDED_BUCKET_KEY: &str =
    "OneTimePromptsDecidedBucket";

/// `permissions::kPermissionPromptSurveyUrlKey`.
pub const PERMISSION_PROMPT_SURVEY_URL_KEY: &str = "PromptSurveyUrl";

/// `permissions::kPermissionsPromptSurveyHadGestureKey`.
pub const PERMISSIONS_PROMPT_SURVEY_HAD_GESTURE_KEY: &str = "HadGesture";

/// `permissions::kPermissionsPromptSurveyReleaseChannelKey`.
pub const PERMISSIONS_PROMPT_SURVEY_RELEASE_CHANNEL_KEY: &str = "ReleaseChannel";

/// `permissions::kPermissionPromptSurveyPepcPromptPositionKey`.
pub const PERMISSION_PROMPT_SURVEY_PEPC_PROMPT_POSITION_KEY: &str = "PepcPromptPosition";

/// `permissions::kPermissionPromptSurveyInitialPermissionStatusKey`.
pub const PERMISSION_PROMPT_SURVEY_INITIAL_PERMISSION_STATUS_KEY: &str = "InitialPermissionStatus";

/// `permissions::kPermissionPromptSurveyPromptOptionsKey`.
pub const PERMISSION_PROMPT_SURVEY_PROMPT_OPTIONS_KEY: &str = "PromptOptions";

/// `permissions::kPermissionPromptSurveyPromptDisplayDurationKey`.
pub const PERMISSION_PROMPT_SURVEY_PROMPT_DISPLAY_DURATION_KEY: &str = "PromptDisplayDuration";

/// `permissions::kRevokedKey`.
pub const REVOKED_KEY: &str = "revoked";

/// `permissions::kRevokedPermissionType`.
pub const REVOKED_PERMISSION_TYPE: &str = "revoked_type";

/// `permissions::kRevokedPermissionSettingValue`.
pub const REVOKED_PERMISSION_SETTING_VALUE: &str = "revoked_value";

/// `permissions::kStorageAccessAPIExplicitPermissionLifetime`: `base::Days(30)`.
pub const STORAGE_ACCESS_API_EXPLICIT_PERMISSION_LIFETIME: TimeDelta = TimeDelta::from_days(30);

/// `permissions::kStorageAccessAPIImplicitPermissionLifetime`: `base::Hours(24)`.
pub const STORAGE_ACCESS_API_IMPLICIT_PERMISSION_LIFETIME: TimeDelta = TimeDelta::from_hours(24);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_and_keys_have_the_values_of_the_cc() {
        assert_eq!(
            CHOOSER_BLUETOOTH_OVERVIEW_URL,
            "https://support.google.com/chrome?p=bluetooth"
        );
        assert_eq!(
            EMBEDDED_CONTENT_HELP_CENTER_URL,
            "https://support.google.com/chrome/?p=embedded_content"
        );
        assert_eq!(
            PERMISSIONS_PROMPT_SURVEY_PROMPT_DISPOSITION_KEY,
            "PromptDisposition"
        );
        assert_eq!(
            PERMISSIONS_PROMPT_SURVEY_PROMPT_DISPOSITION_REASON_KEY,
            "PromptDispositionReason"
        );
        assert_eq!(PERMISSIONS_PROMPT_SURVEY_ACTION_KEY, "Action");
        assert_eq!(PERMISSIONS_PROMPT_SURVEY_REQUEST_TYPE_KEY, "RequestType");
        assert_eq!(
            PERMISSIONS_PROMPT_SURVEY_DISPLAY_TIME_KEY,
            "SurveyDisplayTime"
        );
        assert_eq!(
            PERMISSION_PROMPT_SURVEY_ONE_TIME_PROMPTS_DECIDED_BUCKET_KEY,
            "OneTimePromptsDecidedBucket"
        );
        assert_eq!(PERMISSION_PROMPT_SURVEY_URL_KEY, "PromptSurveyUrl");
        assert_eq!(PERMISSIONS_PROMPT_SURVEY_HAD_GESTURE_KEY, "HadGesture");
        assert_eq!(
            PERMISSIONS_PROMPT_SURVEY_RELEASE_CHANNEL_KEY,
            "ReleaseChannel"
        );
        assert_eq!(
            PERMISSION_PROMPT_SURVEY_PEPC_PROMPT_POSITION_KEY,
            "PepcPromptPosition"
        );
        assert_eq!(
            PERMISSION_PROMPT_SURVEY_INITIAL_PERMISSION_STATUS_KEY,
            "InitialPermissionStatus"
        );
        assert_eq!(PERMISSION_PROMPT_SURVEY_PROMPT_OPTIONS_KEY, "PromptOptions");
        assert_eq!(
            PERMISSION_PROMPT_SURVEY_PROMPT_DISPLAY_DURATION_KEY,
            "PromptDisplayDuration"
        );
        assert_eq!(REVOKED_KEY, "revoked");
        assert_eq!(REVOKED_PERMISSION_TYPE, "revoked_type");
        assert_eq!(REVOKED_PERMISSION_SETTING_VALUE, "revoked_value");
    }

    #[test]
    fn lifetimes_are_thirty_days_and_a_day() {
        assert_eq!(
            STORAGE_ACCESS_API_EXPLICIT_PERMISSION_LIFETIME,
            TimeDelta::from_days(30)
        );
        assert_eq!(
            STORAGE_ACCESS_API_EXPLICIT_PERMISSION_LIFETIME.in_hours(),
            720
        );
        assert_eq!(
            STORAGE_ACCESS_API_IMPLICIT_PERMISSION_LIFETIME.in_hours(),
            24
        );
    }
}
