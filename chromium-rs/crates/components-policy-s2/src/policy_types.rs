// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/policy_types.h`.
//!
//! The C++ enums are unscoped or scoped and are persisted as numbers, so each
//! keeps its C++ order. The `*_MAX` and `*_COUNT` markers are kept as
//! `Max`, `Count` and `Last` variants where the C++ code compares with them.

/// `policy::PolicyScope`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PolicyScope {
    /// USER policies apply to sessions of the current user.
    User = 0,
    /// MACHINE policies apply to any users of the current machine.
    Machine = 1,
}

/// `POLICY_SCOPE_MAX`: the last scope.
pub const POLICY_SCOPE_MAX: PolicyScope = PolicyScope::Machine;

/// `policy::PolicyLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PolicyLevel {
    /// RECOMMENDED policies can be overridden by users. They are meant as a
    /// default value configured by admins, that users can customize.
    Recommended = 0,
    /// MANDATORY policies must be enforced and users can't circumvent them.
    Mandatory = 1,
}

/// `POLICY_LEVEL_MAX`: the last level.
pub const POLICY_LEVEL_MAX: PolicyLevel = PolicyLevel::Mandatory;

/// `policy::PolicySource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PolicySource {
    /// The policy was set because we are running in an enterprise environment.
    EnterpriseDefault = 0,
    /// The policy was set by command line flag for testing purpose.
    CommandLine = 1,
    /// The policy was set by a cloud source.
    Cloud = 2,
    /// The policy was set by an Active Directory source.
    ActiveDirectory = 3,
    /// Deprecated. Not removed to avoid disturbing the reporting enum mapping.
    DeviceLocalAccountOverrideDeprecated = 4,
    /// The policy was set by a platform source.
    Platform = 5,
    /// Deprecated. Not removed to avoid disturbing the reporting enum mapping.
    PriorityCloudDeprecated = 6,
    /// The policy coming from multiple sources and its value has been merged.
    Merged = 7,
    /// The policy was set by Cloud in Ash and piped to Lacros.
    CloudFromAsh = 8,
    /// The policy was set by the DeviceRestrictedManagedGuestSessionEnabled
    /// policy. This source should be kept as highest priority source.
    RestrictedManagedGuestSessionOverride = 9,
}

/// `POLICY_SOURCE_COUNT`: the number of sources.
pub const POLICY_SOURCE_COUNT: usize = 10;

/// `policy::PolicyPriorityBrowser`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PolicyPriorityBrowser {
    /// The policy was set through remapping or debugging.
    EnterpriseDefault = 0,
    /// The policy was set by command line flag for testing purposes.
    CommandLine = 1,
    /// The policy was set by a cloud source at the user level.
    CloudUser = 2,
    /// The policy was set by a platform source at the user level.
    PlatformUser = 3,
    /// The policy was set by a cloud source at the machine level.
    CloudMachine = 4,
    /// The policy was set by a cloud source at the user level. Its priority is
    /// raised above that of cloud machine policies.
    CloudUserRaised = 5,
    /// The policy was set by a platform source at the machine level.
    PlatformMachine = 6,
    /// The policy was set by a platform source at the machine level. Its
    /// priority is raised above that of platform machine policies.
    CloudMachineRaised = 7,
    /// The policy was set by a cloud source at the user level. Its priority is
    /// raised above that of platform and cloud machine policies.
    CloudUserDoubleRaised = 8,
    /// The policy coming from multiple sources and its value has been merged.
    Merged = 9,
}

/// `policy::PolicyFetchReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum PolicyFetchReason {
    #[default]
    Unspecified,
    /// Policy fetched at browser start, e.g. device policies at Ash start.
    BrowserStart,
    /// Policy fetches triggered by the Chrome Remote Desktop policy watcher.
    CrdHostPolicyWatcher,
    /// Required policy fetch during device enrollment.
    DeviceEnrollment,
    /// Policy fetch triggered by incoming FCM invalidation.
    Invalidation,
    /// ChromeOS policy fetch request from Lacros to Ash.
    Lacros,
    /// CloudPolicyClient registration changed (e.g. during startup).
    RegistrationChanged,
    /// Various retry reasons based on DMServer status, see
    /// `CloudPolicyRefreshScheduler`.
    RetryAfterStatusServiceActivationPending,
    RetryAfterStatusServicePolicyNotFound,
    RetryAfterStatusServiceTooManyRequests,
    RetryAfterStatusRequestFailed,
    RetryAfterStatusTemporaryUnavailable,
    RetryAfterStatusCannotSignRequest,
    RetryAfterStatusRequestInvalid,
    RetryAfterStatusHttpStatusError,
    RetryAfterStatusResponseDecodingError,
    RetryAfterStatusServiceManagementNotSupported,
    RetryAfterStatusRequestTooLarge,
    /// Scheduled policy refresh (e.g. once per day).
    Scheduled,
    /// Policy fetch triggered by sign-in.
    Signin,
    /// A placeholder reason used for tests (should not occur in production).
    Test,
    /// Policy fetched as requested by the user, e.g. through chrome://policy.
    UserRequest,
    /// Policy fetch as previous request failed.
    Retry,
    /// Schema Update.
    SchemaUpdated,
    /// Disconnect from cloud management.
    Disconnect,
    /// Policy fetch triggered by the ExtensionInstallPolicyService before an
    /// extension is installed.
    ExtensionInstall,
    /// Policy fetch triggered by the ExtensionInstallPolicyService during
    /// initialization.
    ExtensionInstallInitialization,
    /// Policy fetch triggered by DM token renewal.
    DmTokenRenewal,
    /// Policy fetch requested because a secure remote command failed signature
    /// verification, in case the policy key was rotated.
    RemoteCommandBadSignature,
}
