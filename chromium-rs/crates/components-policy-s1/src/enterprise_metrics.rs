// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Enum values and histogram names of enterprise events.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MetricEnrollment {
    MetricEnrollmentCancelled = 0,
    MetricEnrollmentStarted = 1,
    MetricEnrollmentNetworkFailed = 2,
    MetricEnrollmentLoginFailed = 3,
    MetricEnrollmentNotSupported = 4,
    MetricEnrollmentOK = 7,
    MetricEnrollmentRegisterPolicyInvalidSerial = 8,
    MetricEnrollmentInvalidEnrollmentMode = 14,
    MetricEnrollmentLockboxTimeoutError = 16,
    MetricEnrollmentLockDomainMismatch = 17,
    MetricEnrollmentRegisterPolicyMissingLicenses = 18,
    MetricEnrollmentRobotAuthCodeFetchFailed = 19,
    MetricEnrollmentRobotRefreshTokenFetchFailed = 20,
    MetricEnrollmentRobotRefreshTokenStoreFailed = 21,
    MetricEnrollmentRegisterPolicyDeprovisioned = 22,
    MetricEnrollmentRegisterPolicyDomainMismatch = 23,
    MetricEnrollmentTriggered = 24,
    MetricEnrollmentRestarted = 25,
    MetricEnrollmentNoStateKeys = 27,
    MetricEnrollmentPolicyValidationFailed = 28,
    MetricEnrollmentCloudPolicyStoreError = 29,
    MetricEnrollmentRegisterPolicyPayloadInvalid = 31,
    MetricEnrollmentRegisterPolicyDeviceNotFound = 32,
    MetricEnrollmentRegisterPolicyDMTokenInvalid = 33,
    MetricEnrollmentRegisterPolicyActivationPending = 34,
    MetricEnrollmentRegisterPolicyDeviceIdConflict = 35,
    MetricEnrollmentRegisterPolicyNotFound = 36,
    MetricEnrollmentRegisterPolicyRequestFailed = 37,
    MetricEnrollmentRegisterPolicyTempUnavailable = 38,
    MetricEnrollmentRegisterPolicyHttpError = 39,
    MetricEnrollmentRegisterPolicyResponseInvalid = 40,
    MetricEnrollmentAccountNotFound = 41,
    MetricEnrollmentPrecheckDomainMismatch = 44,
    MetricEnrollmentLockBackendInvalid = 45,
    MetricEnrollmentLockAlreadyLocked = 46,
    MetricEnrollmentLockSetError = 47,
    MetricEnrollmentLockFinalizeError = 48,
    MetricEnrollmentLockReadbackError = 49,
    MetricEnrollmentAttributeUpdateFailed = 50,
    MetricEnrollmentLockModeMismatch = 51,
    MetricEnrollmentRegistrationCertificateFetchFailed = 52,
    MetricEnrollmentRegisterCannotSignRequest = 53,
    MetricEnrollmentNoDeviceIdentification = 54,
    MetricEnrollmentActiveDirectoryPolicyFetchFailed = 55,
    MetricEnrollmentStoreDMTokenFailed = 56,
    MetricEnrollmentLicenseRequestFailed = 57,
    MetricEnrollmentRegisterConsumerAccountWithPackagedLicense = 58,
    MetricEnrollmentDeviceNotPreProvisioned = 59,
    MetricEnrollmentRegisterEnterpriseAccountIsNotEligibleToEnroll = 60,
    MetricEnrollmentRegisterEnterpriseTosHasNotBeenAccepted = 61,
    MetricEnrollmentTooManyRequests = 62,
    MetricEnrollmentIllegalAccountForPackagedEDULicense = 63,
    MetricEnrollmentMayNotBlockDevMode = 64,
    MetricEnrollmentInvalidPackagedDeviceForKIOSK = 65,
    MetricEnrollmentRegistrationCertificateFetchUnspecifiedFailure = 66,
    MetricEnrollmentRegistrationCertificateFetchBadRequest = 67,
    MetricEnrollmentRegistrationCertificateFetchNotAvailable = 68,
    MetricEnrollmentOrgUnitEnrollmentLimitExceeded = 69,
    MetricEnrollmentDeviceManagementError = 70,
}

impl MetricEnrollment {
    /// The last entry of the enum (`kMaxValue`).
    pub const MAX_VALUE: Self = Self::MetricEnrollmentDeviceManagementError;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MetricPolicyRefresh {
    MetricPolicyRefreshChanged = 0,
    MetricPolicyRefreshChangedNoInvalidations = 1,
    MetricPolicyRefreshUnchanged = 2,
    MetricPolicyRefreshInvalidatedChanged = 3,
    MetricPolicyRefreshInvalidatedUnchanged = 4,
    MetricPolicyRefreshSize = 5,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PolicyInvalidationType {
    PolicyInvalidationTypeNoPayload = 0,
    PolicyInvalidationTypeNormal = 1,
    PolicyInvalidationTypeNoPayloadExpired = 3,
    PolicyInvalidationTypeExpired = 4,
    PolicyInvalidationTypeSize = 5,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PolicyDeviceIdValidity {
    Valid = 0,
    ActualIdUnknown = 1,
    Missing = 2,
    Invalid = 3,
}

impl PolicyDeviceIdValidity {
    /// The last entry of the enum (`kMaxValue`).
    pub const MAX_VALUE: Self = Self::Invalid;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PolicyPromotionBannerAction {
    BannerDismissed = 0,
    BannerRedirected = 1,
}

impl PolicyPromotionBannerAction {
    /// The last entry of the enum (`kMaxValue`).
    pub const MAX_VALUE: Self = Self::BannerRedirected;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ManagementPromotionBannerAction {
    ManagementBannerDismissed = 0,
    ManagementRedirected = 1,
}

impl ManagementPromotionBannerAction {
    /// The last entry of the enum (`kMaxValue`).
    pub const MAX_VALUE: Self = Self::ManagementRedirected;
}

pub const METRIC_USER_POLICY_REFRESH: &str = "Enterprise.PolicyRefresh2";
pub const METRIC_USER_POLICY_INVALIDATIONS: &str = "Enterprise.PolicyInvalidations";
pub const METRIC_DEVICE_POLICY_REFRESH: &str = "Enterprise.DevicePolicyRefresh3";
pub const METRIC_DEVICE_POLICY_INVALIDATIONS: &str = "Enterprise.DevicePolicyInvalidations2";
pub const METRIC_DEVICE_LOCAL_ACCOUNT_POLICY_REFRESH: &str =
    "Enterprise.DeviceLocalAccountPolicyRefresh3";
pub const METRIC_DEVICE_LOCAL_ACCOUNT_POLICY_INVALIDATIONS: &str =
    "Enterprise.DeviceLocalAccountPolicyInvalidations2";
pub const METRIC_CBCM_POLICY_REFRESH: &str = "Enterprise.CBCMPolicyRefresh";
pub const METRIC_USER_EXTENSION_INSTALL_POLICY_REFRESH: &str =
    "Enterprise.ExtensionInstallPolicyRefresh";
pub const METRIC_DEVICE_EXTENSION_INSTALL_POLICY_REFRESH: &str =
    "Enterprise.DeviceExtensionInstallPolicyRefresh";
pub const METRIC_CBCM_EXTENSION_INSTALL_POLICY_REFRESH: &str =
    "Enterprise.CBCMExtensionInstallPolicyRefresh";
pub const METRIC_CBCM_POLICY_INVALIDATIONS: &str = "Enterprise.CBCMPolicyInvalidations";
pub const METRIC_USER_EXTENSION_INSTALL_POLICY_INVALIDATIONS: &str =
    "Enterprise.ExtensionInstallPolicyInvalidations";
pub const METRIC_DEVICE_EXTENSION_INSTALL_POLICY_INVALIDATIONS: &str =
    "Enterprise.DeviceExtensionInstallPolicyInvalidations";
pub const METRIC_CBCM_EXTENSION_INSTALL_POLICY_INVALIDATIONS: &str =
    "Enterprise.CBCMExtensionInstallPolicyInvalidations";
pub const METRIC_USER_REMOTE_COMMAND_INVALIDATIONS: &str =
    "Enterprise.UserRemoteCommandInvalidations";
pub const METRIC_DEVICE_REMOTE_COMMAND_INVALIDATIONS: &str =
    "Enterprise.DeviceRemoteCommandInvalidations";
pub const METRIC_CBCM_REMOTE_COMMAND_INVALIDATIONS: &str =
    "Enterprise.CBCMRemoteCommandInvalidations";
pub const METRIC_USER_REMOTE_COMMAND_RECEIVED: &str = "Enterprise.UserRemoteCommand.Received";
pub const METRIC_USER_REMOTE_COMMAND_EXECUTED_TEMPLATE: &str =
    "Enterprise.UserRemoteCommand.Executed.%s";
pub const METRIC_DEVICE_REMOTE_COMMAND_RECEIVED: &str = "Enterprise.DeviceRemoteCommand.Received";
pub const METRIC_DEVICE_REMOTE_COMMAND_CRD_RESULT_TEMPLATE: &str =
    "Enterprise.DeviceRemoteCommand.Crd.%s.%s.Result";
pub const METRIC_DEVICE_REMOTE_COMMAND_CRD_SESSION_DURATION_TEMPLATE: &str =
    "Enterprise.DeviceRemoteCommand.Crd.%s.%s.SessionDuration";
pub const METRIC_DEVICE_REMOTE_COMMAND_EXECUTED_TEMPLATE: &str =
    "Enterprise.DeviceRemoteCommand.Executed.%s";
pub const METRIC_CBCM_REMOTE_COMMAND_RECEIVED: &str = "Enterprise.CBCMRemoteCommand.Received";
pub const METRIC_CBCM_REMOTE_COMMAND_EXECUTED_TEMPLATE: &str =
    "Enterprise.CBCMRemoteCommand.Executed.%s";
pub const UMA_PSM_SUCCESS_TIME: &str = "Enterprise.AutoEnrollmentPrivateSetMembershipSuccessTime";
pub const UMA_PSM_RESULT: &str = "Enterprise.AutoEnrollmentPsmResult";
pub const UMA_PSM_NETWORK_ERROR_CODE: &str = "Enterprise.AutoEnrollmentPsmRequestNetworkErrorCode";
pub const UMA_PSM_DM_SERVER_REQUEST_STATUS: &str =
    "Enterprise.AutoEnrollmentPsmDmServerRequestStatus";
pub const UMA_SUFFIX_INITIAL_ENROLLMENT: &str = ".InitialEnrollment";
pub const UMA_SUFFIX_FRE: &str = ".ForcedReenrollment";
pub const UMA_STATE_DETERMINATION_DEVICE_IDENTIFIER_STATUS: &str =
    "Enterprise.StateDetermination.DeviceIdentifierStatus";
pub const UMA_STATE_DETERMINATION_ENABLED: &str = "Enterprise.StateDetermination.Enabled";
pub const UMA_STATE_DETERMINATION_ON_FLEX: &str = "Enterprise.StateDetermination.OnFlex";
pub const UMA_STATE_DETERMINATION_OWNERSHIP_STATUS: &str =
    "Enterprise.StateDetermination.OwnershipStatus";
pub const UMA_STATE_DETERMINATION_PSM_REPORTED_AVAILABLE_STATE: &str =
    "Enterprise.StateDetermination.PsmReportedAvailableState";
pub const UMA_STATE_DETERMINATION_PSM_RLWE_OPRF_REQUEST_DM_STATUS_CODE: &str =
    "Enterprise.StateDetermination.PsmRlweOprfRequest.DmStatusCode";
pub const UMA_STATE_DETERMINATION_PSM_RLWE_OPRF_REQUEST_NETWORK_ERROR_CODE: &str =
    "Enterprise.StateDetermination.PsmRlweOprfRequest.NetworkErrorCode";
pub const UMA_STATE_DETERMINATION_PSM_RLWE_QUERY_REQUEST_DM_STATUS_CODE: &str =
    "Enterprise.StateDetermination.PsmRlweQueryRequest.DmStatusCode";
pub const UMA_STATE_DETERMINATION_PSM_RLWE_QUERY_REQUEST_NETWORK_ERROR_CODE: &str =
    "Enterprise.StateDetermination.PsmRlweQueryRequest.NetworkErrorCode";
pub const UMA_STATE_DETERMINATION_STATE_KEYS_RETRIEVAL_ERROR_TYPE: &str =
    "Enterprise.StateDetermination.StateKeys.RetrievalErrorType";
pub const UMA_STATE_DETERMINATION_STATE_REQUEST_DM_STATUS_CODE: &str =
    "Enterprise.StateDetermination.StateRequest.DmStatusCode";
pub const UMA_STATE_DETERMINATION_STATE_REQUEST_NETWORK_ERROR_CODE: &str =
    "Enterprise.StateDetermination.StateRequest.NetworkErrorCode";
pub const UMA_STATE_DETERMINATION_STATE_RETURNED: &str =
    "Enterprise.StateDetermination.StateReturned";
pub const UMA_STATE_DETERMINATION_TOTAL_DURATION_BY_STATE: &str =
    "Enterprise.StateDetermination.TotalDurationByState";
pub const UMA_STATE_DETERMINATION_TOTAL_DURATION: &str =
    "Enterprise.StateDetermination.TotalDuration";
pub const UMA_STATE_DETERMINATION_STATUS: &str = "Enterprise.StateDetermination.Status";
pub const UMA_STATE_DETERMINATION_IS_INITIAL_BY_STATE: &str =
    "Enterprise.StateDetermination.IsInitialByState";
pub const UMA_PREFIX_ENROLLMENT_TOKEN_BASED_OOBE_CONFIG: &str =
    "Enterprise.TokenBasedEnrollmentOobeConfig";
pub const UMA_SUFFIX_CONNECTION_ERROR: &str = ".ConnectionError";
pub const UMA_SUFFIX_STATE_KEYS_RETRIEVAL_ERROR: &str = ".StateKeysRetrievalError";
pub const UMA_SUFFIX_DISABLED: &str = ".Disabled";
pub const UMA_SUFFIX_ENROLLMENT: &str = ".Enrollment";
pub const UMA_SUFFIX_NO_ENROLLMENT: &str = ".NoEnrollment";
pub const UMA_SUFFIX_SERVER_ERROR: &str = ".ServerError";
pub const UMA_POLICY_BANNER_DISPLAYED: &str = "Enterprise.PolicyPromotionBannerDisplayed";
pub const UMA_POLICY_BANNER_ACTION: &str = "Enterprise.PolicyPromotionBannerAction";
pub const UMA_MANAGEMENT_BANNER_DISPLAYED: &str = "Enterprise.ManagementPromotionBannerDisplayed";
pub const UMA_MANAGEMENT_BANNER_ACTION: &str = "Enterprise.ManagementPromotionBannerAction";
