// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/public/auth_factor_engine.h`.
//!
//! The header is an interface only. `AuthFactorEngine` becomes the trait
//! [`AuthFactorEngine`], and its observer becomes [`FactorEngineObserver`]. The
//! observer is shared, so its methods take `&self`, and an observer that
//! changes its state uses interior mutability.

use std::rc::Rc;

use chromeos_ash_s10::common_types::{AshAuthFactor, AuthProofToken, AuthPurpose};
use components_user_manager_s1::account_id::AccountId;

/// `AuthFactorEngine::FactorEngineObserver`.
pub trait FactorEngineObserver {
    /// `OnFactorPresenceChecked`.
    fn on_factor_presence_checked(&self, factor: AshAuthFactor, factor_present: bool);

    /// `OnFactorAttempt`.
    fn on_factor_attempt(&self, factor: AshAuthFactor);

    /// `OnFactorAttemptResult`.
    fn on_factor_attempt_result(&self, factor: AshAuthFactor, success: bool);

    /// `OnPolicyChanged`.
    fn on_policy_changed(&self, factor: AshAuthFactor);

    /// `OnLockoutChanged`.
    fn on_lockout_changed(&self, factor: AshAuthFactor);

    /// `OnFactorSpecificRestrictionsChanged`.
    fn on_factor_specific_restrictions_changed(&self, factor: AshAuthFactor);

    /// `OnCriticalError`.
    fn on_critical_error(&self, factor: AshAuthFactor);

    /// `OnFactorCustomSignal`.
    fn on_factor_custom_signal(&self, factor: AshAuthFactor);
}

/// `AuthFactorEngine::UsageAllowed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageAllowed {
    /// `kEnabled`: allow authentication attempts.
    Enabled,
    /// `kDisabledParallelAttempt`: enqueue or discard authentication attempts.
    DisabledParallelAttempt,
    /// `kDisabled`: discard authentication attempts.
    Disabled,
}

/// `AuthFactorEngine::CleanupCallback`.
pub type CleanupCallback = Box<dyn FnOnce(AshAuthFactor)>;
/// `AuthFactorEngine::CommonInitCallback`.
pub type CommonInitCallback = Box<dyn FnOnce(AshAuthFactor)>;
/// `AuthFactorEngine::ShutdownCallback`.
pub type ShutdownCallback = Box<dyn FnOnce(AshAuthFactor)>;

/// `ash::AuthFactorEngine`.
pub trait AuthFactorEngine {
    /// `GetFactor`.
    fn get_factor(&self) -> AshAuthFactor;

    /// `InitializeCommon`.
    fn initialize_common(&mut self, callback: CommonInitCallback);

    /// `ShutdownCommon`.
    fn shutdown_common(&mut self, callback: ShutdownCallback);

    /// `StartAuthFlow`.
    fn start_auth_flow(
        &mut self,
        account: &AccountId,
        purpose: AuthPurpose,
        observer: Rc<dyn FactorEngineObserver>,
    );

    /// `UpdateObserver`.
    fn update_observer(&mut self, observer: Rc<dyn FactorEngineObserver>);

    /// `CleanUp`.
    fn clean_up(&mut self, callback: CleanupCallback);

    /// `StopAuthFlow`.
    fn stop_auth_flow(&mut self, callback: ShutdownCallback);

    /// `StoreAuthenticationContext`.
    fn store_authentication_context(&mut self) -> AuthProofToken;

    /// `SetUsageAllowed`.
    fn set_usage_allowed(&mut self, usage: UsageAllowed);

    /// `IsDisabledByPolicy`.
    fn is_disabled_by_policy(&mut self) -> bool;

    /// `IsLockedOut`.
    fn is_locked_out(&mut self) -> bool;

    /// `IsFactorSpecificRestricted`.
    fn is_factor_specific_restricted(&mut self) -> bool;

    /// `InitializationTimedOut`. Does nothing by default.
    fn initialization_timed_out(&mut self) {}

    /// `ShutdownTimedOut`. Does nothing by default.
    fn shutdown_timed_out(&mut self) {}

    /// `StartFlowTimedOut`. Does nothing by default.
    fn start_flow_timed_out(&mut self) {}

    /// `StopFlowTimedOut`. Does nothing by default.
    fn stop_flow_timed_out(&mut self) {}

    /// `OnSuccessfulAuthentiation`, with the name of the C++. Does nothing by
    /// default.
    fn on_successful_authentiation(&mut self) {}
}
