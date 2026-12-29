// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/public/auth_policy_connector.h`.
//!
//! [`AuthPolicyConnector`] answers the policy questions about the local auth
//! factors of an account. The C++ `static Get()` reads the global `AuthParts`.
//! Here the connector of this thread is kept in a `thread_local!`, which
//! [`set_auth_policy_connector`] sets and [`get`] reads.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s10::common_types::{AshAuthFactor, AuthFactorsSet, LocalAuthFactorsComplexity};
use components_user_manager_s1::account_id::AccountId;

thread_local! {
    /// The connector of this thread: `AuthParts::Get()->GetAuthPolicyConnector()`.
    static CONNECTOR: RefCell<Option<Rc<dyn AuthPolicyConnector>>> = const { RefCell::new(None) };
}

/// Sets the connector of this thread. `None` removes it.
pub fn set_auth_policy_connector(connector: Option<Rc<dyn AuthPolicyConnector>>) {
    CONNECTOR.with(|current| *current.borrow_mut() = connector);
}

/// `AuthPolicyConnector::Get()`: the connector of this thread, if one is set.
pub fn get() -> Option<Rc<dyn AuthPolicyConnector>> {
    CONNECTOR.with(|current| current.borrow().clone())
}

/// `AuthPolicyConnector`: the policy of the auth factors of an account.
pub trait AuthPolicyConnector {
    /// `SetLoginScreenAuthPolicyConnector`. The default does nothing, as in
    /// C++.
    fn set_login_screen_auth_policy_connector(&self, _connector: Option<&dyn AuthPolicyConnector>) {
    }

    /// `GetRecoveryInitialState`: `true` if the recovery opt-in UIs should be
    /// shown for the user, and `false` otherwise.
    fn get_recovery_initial_state(&self, account: &AccountId) -> Option<bool>;

    /// `GetRecoveryDefaultState`: `true` if the recovery auth factor should be
    /// activated (by default or by policy), and `false` otherwise.
    ///
    /// For non-managed users this value is used only in opt-in UIs. In-session,
    /// cryptohome says whether the recovery factor is configured. For managed
    /// users this value may change with the policy, and it may not match the
    /// state in cryptohome.
    fn get_recovery_default_state(&self, account: &AccountId) -> Option<bool>;

    /// `GetRecoveryMandatoryState`: non-empty if the recovery factor is
    /// enforced by the policy.
    fn get_recovery_mandatory_state(&self, account: &AccountId) -> Option<bool>;

    /// `GetLocalAuthFactorsComplexity`: the complexity policy of the local
    /// auth factors.
    fn get_local_auth_factors_complexity(
        &self,
        account: &AccountId,
    ) -> Option<LocalAuthFactorsComplexity>;

    /// `AllowedLocalAuthFactors`: the local auth factors that the policy
    /// allows.
    ///
    /// For non-managed users this is `None`, so there are no restrictions. For
    /// managed users the default is an empty set, with no local auth factors.
    /// Once the policy is set, the set has the `AshAuthFactor`s it allows.
    fn allowed_local_auth_factors(&self, account: &AccountId) -> Option<AuthFactorsSet>;

    /// `IsPinAllowedByQuickUnlockPolicy`.
    fn is_pin_allowed_by_quick_unlock_policy(&self, account: &AccountId) -> Option<bool>;

    /// `IsAuthFactorManaged`.
    fn is_auth_factor_managed(&self, account: &AccountId, auth_factor: AshAuthFactor) -> bool;

    /// `IsAuthFactorUserModifiable`.
    fn is_auth_factor_user_modifiable(
        &self,
        account: &AccountId,
        auth_factor: AshAuthFactor,
    ) -> bool;

    /// `OnShutdown`. The default does nothing, as in C++.
    fn on_shutdown(&self) {}
}
