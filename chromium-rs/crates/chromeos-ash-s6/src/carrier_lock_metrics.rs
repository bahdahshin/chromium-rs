// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/carrier_lock/metrics.h`.
//!
//! The enums are persisted to logs. Their values must not change. Each
//! `kMaxValue` of C++ is the associated constant `MAX_VALUE`.

/// `ash::carrier_lock::ConfigurationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConfigurationResult {
    ModemLocked = 0,
    ModemNotLocked = 1,
    ModemUnlocked = 2,
    ModemRelocked = 3,
}

impl ConfigurationResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ModemRelocked;
}

/// `ash::carrier_lock::FcmNotification`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FcmNotification {
    UpdateProfile = 0,
    UnlockDevice = 1,
    UpdateProfileBeforeInit = 2,
    UnlockDeviceBeforeInit = 3,
    UpdateProfileWhileBusy = 4,
    UnlockDeviceWhileBusy = 5,
}

impl FcmNotification {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UnlockDeviceWhileBusy;
}

/// `ash::carrier_lock::FcmResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FcmResult {
    Registered = 0,
    Subscribed = 1,
}

impl FcmResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Subscribed;
}

/// `ash::carrier_lock::InitialState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InitialState {
    FirstConfiguration = 0,
    ObsoleteConfiguration = 1,
    ModemImeiChanged = 2,
    AlreadyConfigured = 3,
    EmptySignedConfig = 4,
}

impl InitialState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::EmptySignedConfig;
}

/// `ash::carrier_lock::ProvisioningResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProvisioningResult {
    ConfigLocked = 0,
    ConfigUnlocked = 1,
    ConfigTempUnlocked = 2,
    ConfigInvalid = 3,
}

impl ProvisioningResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ConfigInvalid;
}

/// `ash::carrier_lock::PsmResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PsmResult {
    DeviceUnlocked = 0,
    DeviceLocked = 1,
}

impl PsmResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DeviceLocked;
}

/// `ash::carrier_lock::LockState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LockState {
    NotConfigured = 0,
    CompatibleSim = 1,
    IncompatibleSim = 2,
    ProperlyUnlocked = 3,
    IncorrectlyLocked = 4,
}

impl LockState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::IncorrectlyLocked;
}

/// `kInitializationTriggerFirstRun`.
pub const INITIALIZATION_TRIGGER_FIRST_RUN: &str =
    "Network.Cellular.CarrierLock.Initialization.FirstRun";
/// `kInitializationTriggerNetwork`.
pub const INITIALIZATION_TRIGGER_NETWORK: &str =
    "Network.Cellular.CarrierLock.Initialization.Network";
/// `kInitializationTriggerRetryStep`.
pub const INITIALIZATION_TRIGGER_RETRY_STEP: &str =
    "Network.Cellular.CarrierLock.Initialization.RetryStep";
/// `kInitializationTriggerScheduler`.
pub const INITIALIZATION_TRIGGER_SCHEDULER: &str =
    "Network.Cellular.CarrierLock.Initialization.Scheduler";
/// `kConfigurationStateAfterInitialization`.
pub const CONFIGURATION_STATE_AFTER_INITIALIZATION: &str =
    "Network.Cellular.CarrierLock.ConfigurationStateAfterInitialization";
/// `kFcmNotificationType`.
pub const FCM_NOTIFICATION_TYPE: &str = "Network.Cellular.CarrierLock.FcmNotificationType";
/// `kFcmCommunicationResult`.
pub const FCM_COMMUNICATION_RESULT: &str = "Network.Cellular.CarrierLock.FcmCommunicationResult";
/// `kLockState`.
pub const LOCK_STATE: &str = "Network.Cellular.CarrierLock.LockState";
/// `kModemConfigurationResult`.
pub const MODEM_CONFIGURATION_RESULT: &str =
    "Network.Cellular.CarrierLock.ModemConfigurationResult";
/// `kNumConsecutiveConfigurationFailures`.
pub const NUM_CONSECUTIVE_CONFIGURATION_FAILURES: &str =
    "Network.Cellular.CarrierLock.NumConsecutiveConfigurationFailures";
/// `kNumConsecutiveFailuresBeforeLock`.
pub const NUM_CONSECUTIVE_FAILURES_BEFORE_LOCK: &str =
    "Network.Cellular.CarrierLock.NumConsecutiveFailuresBeforeLock";
/// `kNumConsecutiveFailuresBeforeUnlock`.
pub const NUM_CONSECUTIVE_FAILURES_BEFORE_UNLOCK: &str =
    "Network.Cellular.CarrierLock.NumConsecutiveFailuresBeforeUnlock";
/// `kProvisioningServerResponse`.
pub const PROVISIONING_SERVER_RESPONSE: &str =
    "Network.Cellular.CarrierLock.ProvisioningServerResponse";
/// `kPsmClaimResponse`.
pub const PSM_CLAIM_RESPONSE: &str = "Network.Cellular.CarrierLock.PsmClaimResponse";
/// `kErrorPsmClaim`.
pub const ERROR_PSM_CLAIM: &str = "Network.Cellular.CarrierLock.Error.PsmClaim";
/// `kErrorProvisioning`.
pub const ERROR_PROVISIONING: &str = "Network.Cellular.CarrierLock.Error.Provisioning";
/// `kErrorFcmTopic`.
pub const ERROR_FCM_TOPIC: &str = "Network.Cellular.CarrierLock.Error.FcmTopic";
/// `kErrorModemSetup`.
pub const ERROR_MODEM_SETUP: &str = "Network.Cellular.CarrierLock.Error.ModemSetup";
/// `kErrorManagerInitialization`.
pub const ERROR_MANAGER_INITIALIZATION: &str =
    "Network.Cellular.CarrierLock.Error.ManagerInitialization";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_values_are_the_last_entries() {
        assert_eq!(ConfigurationResult::MAX_VALUE as i32, 3);
        assert_eq!(FcmNotification::MAX_VALUE as i32, 5);
        assert_eq!(FcmResult::MAX_VALUE as i32, 1);
        assert_eq!(InitialState::MAX_VALUE as i32, 4);
        assert_eq!(ProvisioningResult::MAX_VALUE as i32, 3);
        assert_eq!(PsmResult::MAX_VALUE as i32, 1);
        assert_eq!(LockState::MAX_VALUE as i32, 4);
    }
}
