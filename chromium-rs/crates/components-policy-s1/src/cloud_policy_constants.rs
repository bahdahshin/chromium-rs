// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants of the device management protocol and the policy verification
//! key. Values are copied from `cloud_policy_constants.h` and `.cc`.

/// Constants related to the device management protocol.
pub mod dm_protocol {
    /// Status codes sent in the `error_code` field of `PolicyFetchResponse`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    #[repr(i32)]
    pub enum PolicyFetchStatus {
        PolicyFetchSuccess = 200,
        PolicyFetchErrorNotFound = 902,
    }

    pub const VALUE_REQUEST_RENEW_DM_TOKEN: &str = "renew_dm_token";
    pub const CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_ANDROID_TYPE: &str =
        "google/chrome/machine-level-user-android";
    pub const CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_IOS_TYPE: &str =
        "google/chrome/machine-level-user-ios";
    pub const CHROME_USER_POLICY_ANDROID_TYPE: &str = "google/android/user";
    pub const CHROME_USER_POLICY_IOS_TYPE: &str = "google/ios/user";
    pub const PARAM_AGENT: &str = "agent";
    pub const PARAM_APP_TYPE: &str = "apptype";
    pub const PARAM_CRITICAL: &str = "critical";
    pub const PARAM_DEVICE_ID: &str = "deviceid";
    pub const PARAM_DEVICE_TYPE: &str = "devicetype";
    pub const PARAM_LAST_ERROR: &str = "lasterror";
    pub const PARAM_O_AUTH_TOKEN: &str = "oauth_token";
    pub const PARAM_PLATFORM: &str = "platform";
    pub const PARAM_REQUEST: &str = "request";
    pub const PARAM_RETRY: &str = "retry";
    pub const PARAM_PROFILE_ID: &str = "profileid";
    pub const AUTH_HEADER: &str = "Authorization";
    pub const SERVICE_TOKEN_AUTH_HEADER_PREFIX: &str = "GoogleLogin auth=";
    pub const DM_TOKEN_AUTH_HEADER_PREFIX: &str = "GoogleDMToken token=";
    pub const ENROLLMENT_TOKEN_AUTH_HEADER_PREFIX: &str = "GoogleEnrollmentToken token=";
    pub const O_AUTH_TOKEN_HEADER_PREFIX: &str = "OAuth";
    pub const OIDC_AUTH_HEADER_PREFIX: &str = "GoogleDM3PAuth";
    pub const OIDC_AUTH_TOKEN_HEADER_PREFIX: &str = " oauth_token=";
    pub const OIDC_ID_TOKEN_HEADER_PREFIX: &str = " id_token=";
    pub const OIDC_ENCRYPTED_USER_INFO_PREFIX: &str = " encrypted_user_information=";
    pub const VALUE_APP_TYPE: &str = "Chrome";
    pub const VALUE_BROWSER_UPLOAD_PUBLIC_KEY: &str = "browser_public_key_upload";
    pub const VALUE_DEVICE_TYPE: &str = "2";
    pub const VALUE_REQUEST_AUTO_ENROLLMENT: &str = "enterprise_check";
    pub const VALUE_REQUEST_PSM_HAS_DEVICE_STATE: &str = "enterprise_psm_check";
    pub const VALUE_CHECK_USER_ACCOUNT: &str = "check_user_account";
    pub const VALUE_REQUEST_POLICY: &str = "policy";
    pub const VALUE_REQUEST_REGISTER: &str = "register";
    pub const VALUE_REQUEST_REGISTER_PROFILE: &str = "register_profile";
    pub const VALUE_REQUEST_API_AUTHORIZATION: &str = "api_authorization";
    pub const VALUE_REQUEST_UNREGISTER: &str = "unregister";
    pub const VALUE_REQUEST_UPLOAD_CERTIFICATE: &str = "cert_upload";
    pub const VALUE_REQUEST_UPLOAD_EUICC_INFO: &str = "upload_euicc_info";
    pub const VALUE_REQUEST_DEVICE_STATE_RETRIEVAL: &str = "device_state_retrieval";
    pub const VALUE_REQUEST_UPLOAD_STATUS: &str = "status_upload";
    pub const VALUE_REQUEST_REMOTE_COMMANDS: &str = "remote_commands";
    pub const VALUE_REQUEST_DEVICE_ATTRIBUTE_UPDATE_PERMISSION: &str =
        "device_attribute_update_permission";
    pub const VALUE_REQUEST_DEVICE_ATTRIBUTE_UPDATE: &str = "device_attribute_update";
    pub const VALUE_REQUEST_GCM_ID_UPDATE: &str = "gcm_id_update";
    pub const VALUE_REQUEST_CHECK_ANDROID_MANAGEMENT: &str = "check_android_management";
    pub const VALUE_REQUEST_CERT_BASED_REGISTER: &str = "certificate_based_register";
    pub const VALUE_REQUEST_TOKEN_BASED_REGISTER: &str = "token_based_register";
    pub const VALUE_REQUEST_ACTIVE_DIRECTORY_ENROLL_PLAY_USER: &str =
        "active_directory_enroll_play_user";
    pub const VALUE_REQUEST_ACTIVE_DIRECTORY_PLAY_ACTIVITY: &str = "active_directory_play_activity";
    pub const VALUE_REQUEST_APP_INSTALL_REPORT: &str = "app_install_report";
    pub const VALUE_REQUEST_REGISTER_BROWSER: &str = "register_browser";
    pub const VALUE_REQUEST_REGISTER_POLICY_AGENT: &str = "register_policy_agent";
    pub const VALUE_REQUEST_CHROME_DESKTOP_REPORT: &str = "chrome_desktop_report";
    pub const VALUE_REQUEST_CHROME_OS_USER_REPORT: &str = "chrome_os_user_report";
    pub const VALUE_REQUEST_INITIAL_ENROLLMENT_STATE_RETRIEVAL: &str =
        "device_initial_enrollment_state";
    pub const VALUE_REQUEST_UPLOAD_POLICY_VALIDATION_REPORT: &str = "policy_validation_report";
    pub const VALUE_REQUEST_PUBLIC_SAML_USER: &str = "public_saml_user_request";
    pub const VALUE_REQUEST_CERT_PROVISIONING_REQUEST: &str = "client_cert_provisioning";
    pub const VALUE_REQUEST_CHROME_PROFILE_REPORT: &str = "chrome_profile_report";
    pub const VALUE_REQUEST_FM_REGISTRATION_TOKEN_UPLOAD: &str = "fm_registration_token_upload";
    pub const VALUE_REQUEST_DETERMINE_PROMOTION_ELIGIBILITY: &str = "promotion_eligibility";
    pub const VALUE_REQUEST_GENERATE_CHROME_PROFILE_CHALLENGE: &str =
        "generate_chrome_profile_challenge";
    pub const VALUE_REQUEST_USER_MANAGEMENT_STATUS_AND_POLICIES: &str =
        "user_management_status_and_policies";
    pub const CHROME_DEVICE_POLICY_TYPE: &str = "google/chromeos/device";
    pub const CHROME_PUBLIC_ACCOUNT_POLICY_TYPE: &str = "google/chromeos/publicaccount";
    pub const CHROME_EXTENSION_POLICY_TYPE: &str = "google/chrome/extension";
    pub const CHROME_SIGNIN_EXTENSION_POLICY_TYPE: &str = "google/chromeos/signinextension";
    pub const CHROME_MACHINE_LEVEL_EXTENSION_CLOUD_POLICY_TYPE: &str =
        "google/chrome/machine-level-extension";
    pub const CHROME_REMOTE_COMMAND_POLICY_TYPE: &str = "google/chromeos/remotecommand";
    pub const GOOGLE_UPDATE_MACHINE_LEVEL_APPS_POLICY_TYPE: &str = "google/machine-level-apps";
    pub const GOOGLE_UPDATE_MACHINE_LEVEL_OMAHA_POLICY_TYPE: &str = "google/machine-level-omaha";
    pub const CHROME_ASH_USER_REMOTE_COMMAND_TYPE: &str = "google/ash/user/remotecommand";
    pub const CHROME_DEVICE_REMOTE_COMMAND_TYPE: &str = "google/ash/device/remotecommand";
    pub const CHROME_BROWSER_REMOTE_COMMAND_TYPE: &str = "google/chrome/browser/remotecommand";
    pub const CHROME_USER_REMOTE_COMMAND_TYPE: &str = "google/chrome/user/remotecommand";
    pub const CHROME_EXTENSION_INSTALL_MACHINE_LEVEL_CLOUD_POLICY_TYPE: &str =
        "google/extension-install-cloud-policy/chrome/machine";
    pub const CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE_BASE64: &str =
        "Z29vZ2xlL2Nocm9tZS9tYWNoaW5lLWxldmVsLXVzZXI=";

    /// Policy type of machine-level user cloud policy. The Android and iOS values
    /// are the separate constants above.
    pub const CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE: &str =
        "google/chrome/machine-level-user";

    /// Extension install cloud policy type for users, on Chrome (not Chrome OS).
    pub const CHROME_EXTENSION_INSTALL_USER_CLOUD_POLICY_TYPE: &str =
        "google/extension-install-cloud-policy/chrome/user";

    /// Extension install cloud policy type for users, on Chrome OS.
    pub const CHROMEOS_EXTENSION_INSTALL_USER_CLOUD_POLICY_TYPE: &str =
        "google/extension-install-cloud-policy/chromeos/user";

    /// The platform that the user policy type is fetched for. The C++ selects
    /// the value at build time. Here it is an argument, so each branch can be
    /// tested.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum BuildPlatform {
        Linux,
        ChromeOs,
        Android { is_desktop: bool },
        Ios,
    }

    /// Chrome managed-user's policy type when fetching user policy from the DM
    /// server.
    pub fn get_chrome_user_policy_type(platform: BuildPlatform) -> &'static str {
        match platform {
            BuildPlatform::ChromeOs => "google/chromeos/user",
            BuildPlatform::Android { is_desktop: true } => "google/chrome/user",
            BuildPlatform::Android { is_desktop: false } => CHROME_USER_POLICY_ANDROID_TYPE,
            BuildPlatform::Ios => CHROME_USER_POLICY_IOS_TYPE,
            BuildPlatform::Linux => "google/chrome/user",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DeviceManagementStatus {
    DmStatusSuccess = 0,
    DmStatusRequestInvalid = 1,
    DmStatusRequestFailed = 2,
    DmStatusTemporaryUnavailable = 3,
    DmStatusHttpStatusError = 4,
    DmStatusResponseDecodingError = 5,
    DmStatusServiceManagementNotSupported = 6,
    DmStatusServiceDeviceNotFound = 7,
    DmStatusServiceManagementTokenInvalid = 8,
    DmStatusServiceActivationPending = 9,
    DmStatusServiceInvalidSerialNumber = 10,
    DmStatusServiceDeviceIdConflict = 11,
    DmStatusServiceMissingLicenses = 12,
    DmStatusServiceDeprovisioned = 13,
    DmStatusServiceDomainMismatch = 14,
    DmStatusCannotSignRequest = 15,
    DmStatusRequestTooLarge = 16,
    DmStatusServiceTooManyRequests = 17,
    DmStatusServiceDeviceNeedsReset = 18,
    DmStatusServicePolicyNotFound = 902,
    DmStatusServiceArcDisabled = 904,
    DmStatusServiceConsumerAccountWithPackagedLicense = 905,
    DmStatusServiceEnterpriseAccountIsNotEligibleToEnroll = 906,
    DmStatusServiceEnterpriseTosHasNotBeenAccepted = 907,
    DmStatusServiceIllegalAccountForPackagedEduLicense = 908,
    DmStatusServiceInvalidPackagedDeviceForKiosk = 909,
    DmStatusServiceOrgUnitEnrollmentLimitExceeeded = 910,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DeviceMode {
    DeviceModePending = 0,
    DeviceModeNotSet = 1,
    DeviceModeConsumer = 2,
    DeviceModeEnterprise = 3,
    DeprecatedDeviceModeLegacyRetailMode = 5,
    DeprecatedDeviceModeConsumerKioskAutolaunch = 6,
    DeviceModeDemo = 7,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ThirdPartyIdentityType {
    NoThirdPartyManagement = 0,
    OidcManagementDasherBased = 1,
    OidcManagementDasherless = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MarketSegment {
    Unknown = 0,
    Education = 1,
    Enterprise = 2,
}

pub const TEST_DOMAIN1: &str = "example.com";
pub const TEST_DOMAIN2: &str = "chromepolicytest.com";
pub const TEST_DOMAIN3: &str = "managedchrome.com";
pub const KIOSK_SKU_NAME: &str = "GOOGLE.CHROME_KIOSK_ANNUAL";
pub const POLICY_VERIFICATION_KEY_HASH: &str = "1:356l7w";
pub const DEMO_MODE_DOMAIN: &str = "cros-demo-mode.com";
pub const POLICY_FCM_INVALIDATION_SENDER_ID: i64 = 1013309121859;
/// The public half of the key that verifies policy signing keys.
pub const POLICY_VERIFICATION_KEY: &[u8] = &[
    0x30, 0x82, 0x01, 0x22, 0x30, 0x0D, 0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01,
    0x01, 0x05, 0x00, 0x03, 0x82, 0x01, 0x0F, 0x00, 0x30, 0x82, 0x01, 0x0A, 0x02, 0x82, 0x01, 0x01,
    0x00, 0xA7, 0xB3, 0xF9, 0x0D, 0xC7, 0xC7, 0x8D, 0x84, 0x3D, 0x4B, 0x80, 0xDD, 0x9A, 0x2F, 0xF8,
    0x69, 0xD4, 0xD1, 0x14, 0x5A, 0xCA, 0x04, 0x4B, 0x1C, 0xBC, 0x28, 0xEB, 0x5E, 0x10, 0x01, 0x36,
    0xFD, 0x81, 0xEB, 0xE4, 0x3C, 0x16, 0x40, 0xA5, 0x8A, 0xE6, 0x08, 0xEE, 0xEF, 0x39, 0x1F, 0x6B,
    0x10, 0x29, 0x50, 0x84, 0xCE, 0xEE, 0x33, 0x5C, 0x48, 0x4A, 0x33, 0xB0, 0xC8, 0x8A, 0x66, 0x0D,
    0x10, 0x11, 0x9D, 0x6B, 0x55, 0x4C, 0x9A, 0x62, 0x40, 0x9A, 0xE2, 0xCA, 0x21, 0x01, 0x1F, 0x10,
    0x1E, 0x7B, 0xC6, 0x89, 0x94, 0xDA, 0x39, 0x69, 0xBE, 0x27, 0x28, 0x50, 0x5E, 0xA2, 0x55, 0xB9,
    0x12, 0x3C, 0x79, 0x6E, 0xDF, 0x24, 0xBF, 0x34, 0x88, 0xF2, 0x5E, 0xD0, 0xC4, 0x06, 0xEE, 0x95,
    0x6D, 0xC2, 0x14, 0xBF, 0x51, 0x7E, 0x3F, 0x55, 0x10, 0x85, 0xCE, 0x33, 0x8F, 0x02, 0x87, 0xFC,
    0xD2, 0xDD, 0x42, 0xAF, 0x59, 0xBB, 0x69, 0x3D, 0xBC, 0x77, 0x4B, 0x3F, 0xC7, 0x22, 0x0D, 0x5F,
    0x72, 0xC7, 0x36, 0xB6, 0x98, 0x3D, 0x03, 0xCD, 0x2F, 0x68, 0x61, 0xEE, 0xF4, 0x5A, 0xF5, 0x07,
    0xAE, 0xAE, 0x79, 0xD1, 0x1A, 0xB2, 0x38, 0xE0, 0xAB, 0x60, 0x5C, 0x0C, 0x14, 0xFE, 0x44, 0x67,
    0x2C, 0x8A, 0x08, 0x51, 0x9C, 0xCD, 0x3D, 0xDB, 0x13, 0x04, 0x57, 0xC5, 0x85, 0xB6, 0x2A, 0x0F,
    0x02, 0x46, 0x0D, 0x2D, 0xCA, 0xE3, 0x3F, 0x84, 0x9E, 0x8B, 0x8A, 0x5F, 0xFC, 0x4D, 0xAA, 0xBE,
    0xBD, 0xE6, 0x64, 0x9F, 0x26, 0x9A, 0x2B, 0x97, 0x69, 0xA9, 0xBA, 0x0B, 0xBD, 0x48, 0xE4, 0x81,
    0x6B, 0xD4, 0x4B, 0x78, 0xE6, 0xAF, 0x95, 0x66, 0xC1, 0x23, 0xDA, 0x23, 0x45, 0x36, 0x6E, 0x25,
    0xF3, 0xC7, 0xC0, 0x61, 0xFC, 0xEC, 0x66, 0x9D, 0x31, 0xD4, 0xD6, 0xB6, 0x36, 0xE3, 0x7F, 0x81,
    0x87, 0x02, 0x03, 0x01, 0x00, 0x01,
];

/// The domains that policies are not loaded from the policy cache for, in
/// Google-branded builds.
pub const POLICY_CACHE_BLOCKED_DOMAINS: [&str; 3] = [TEST_DOMAIN1, TEST_DOMAIN2, TEST_DOMAIN3];

/// Returns the public half of the key that verifies policy signing keys, as
/// bytes.
pub fn get_policy_verification_key() -> Vec<u8> {
    POLICY_VERIFICATION_KEY.to_vec()
}
