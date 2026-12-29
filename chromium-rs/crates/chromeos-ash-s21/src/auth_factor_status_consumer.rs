// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/public/auth_factor_status_consumer.h`.

use std::collections::{BTreeMap, BTreeSet};

use chromeos_ash_s10::common_types::{AshAuthFactor, AuthFactorsSet};
use chromeos_ash_s15::auth_hub_common::AuthHubConnector;

/// `AuthFactorState`. The value of each state of one factor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AuthFactorState {
    /// Transient state during initialization, while engine checks if factor
    /// is present for the user;
    CheckingForPresence,
    /// State that indicates that there is some critical error in factor engine
    /// logic;
    EngineError,
    /// Factor is present, and is ready for authentication;
    FactorReady,
    /// Factor can not be used due to enterprise policy restrictions;
    DisabledByPolicy,
    /// Weaker Factor can not be used until user successfully authenticates with
    /// stronger factor;
    DisabledStrongFactorRequired,
    /// Factor is disabled after number of incorrect attempts. It will not be
    /// re-enabled unless user successfully authenticates with
    /// stronger factor;
    LockedOutIndefinite,
    /// Factor is disabled after number of incorrect attempts. It will be
    /// re-enabled after some timeout;
    LockedOutTemporary,
    /// This state allows particular factors indicate that they are disabled
    /// for some reason that is relevant only for this factor.
    DisabledFactorSpecific,
    /// When one factor attempts an authentication, all other factors are temporary
    /// marked as disabled, to prevent multiple parallel authentication attempts.
    DisabledParallelAttempt,
    /// Indicates that factor is performing an authentication attempt.
    OngoingAttempt,
}

impl AuthFactorState {
    /// `kMaxValue`: the last state.
    pub const MAX_VALUE: AuthFactorState = AuthFactorState::OngoingAttempt;
}

/// `AuthFactorStateSet`, which is a `base::EnumSet` in C++. Here it is an
/// ordered set of the states.
pub type AuthFactorStateSet = BTreeSet<AuthFactorState>;

/// `FactorsStatusMap`, a `base::flat_map` in C++.
pub type FactorsStatusMap = BTreeMap<AshAuthFactor, AuthFactorState>;

/// `AuthFactorStatusConsumer`. The UI of the auth panel implements it. The C++
/// class is abstract with only pure virtual methods, so it is a trait.
pub trait AuthFactorStatusConsumer {
    /// `AuthHub` calls this method, immediately after it gets a reference to
    /// consumer from  `AuthAttemptConsumer::OnUserAuthAttemptConfirmed` call.
    /// It is expected that all factors are in `kCheckingForPresence` state
    /// initially, and subsequent `OnFactorStatusesChanged` would provide an
    /// update. The `connector` provides a way to interact with individual
    /// factors.
    fn initialize_ui(&mut self, factors: AuthFactorsSet, connector: &mut dyn AuthHubConnector);

    /// This should be a very rare event, happening only when AuthHub's
    /// cached data on available factors is stale, and querying AuthEngines
    /// results in a different set of factors. Map includes all present factors
    /// and their statuses.
    /// It is expected that UI might be fully rebuilt in this case.
    fn on_factor_list_changed(&mut self, factors_with_status: FactorsStatusMap);

    /// This method would be called by AuthHub when some factor's state changes.
    /// `incremental_update` contains data only for updated factor statuses.
    ///
    /// While usually there would be single element in the map, there are few
    /// cases when update would affect multiple factors:
    /// * First update after `InitializeUi`, which would provide initial state;
    /// * Authentication attempt with particular factor would change state of
    ///   that factor to `kOngoingAttempt` and all other factors to
    ///   `kDisabledParallelAttempt`;
    /// * Policy change might affect multiple factors.
    fn on_factor_statuses_changed(&mut self, incremental_update: FactorsStatusMap);

    /// This method would be called by AuthHub when some factor sends a custom
    /// signal to the UI. Such signals are used to indicate some state changes
    /// that are not covered by AuthFactorState, for example, SmartUnlockEngine
    /// might indicate user action is required to complete authentication.
    fn on_factor_custom_signal(&mut self, factor: AshAuthFactor);

    /// This method would be called by AuthHub upon attempt failure.
    /// UI can provide additional visual feedback in this case.
    /// The order of notifications is the following:
    /// 1) `OnFactorStatusesChanged`
    /// 2) `OnAuthenticationFailure`
    fn on_factor_auth_failure(&mut self, factor: AshAuthFactor);

    /// This method would be called by AuthHub upon auth success.
    /// There will be no prior `OnFactorStatusesChanged` call, factor would
    /// still be in `kOngoingAttempt` state, to prevent additional attempts.
    fn on_factor_auth_success(&mut self, factor: AshAuthFactor);

    /// This method would be called by AuthHub to indicate end of interaction
    /// between AuthHub and UI panel. After this call AuthHub drops a reference
    /// to this object and `connector` object from `InitializeUi` call should also
    /// be considered invalid.
    fn on_end_authentication(&mut self);
}
