// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/device_signals/core/browser/user_delegate.h`.
//!
//! [`UserDelegate`] gives the device signals the user that they are about. The
//! C++ class is pure virtual, so it is a trait. The methods that exist only on
//! ChromeOS and on Android are in the traits [`ChromeOsUserDelegate`] and
//! [`AndroidUserDelegate`], which extend [`UserDelegate`].

use std::collections::BTreeSet;
use std::rc::Rc;

use components_policy_s2::policy_types::PolicyScope;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `UserDelegate::SignalsDependencyDelegate`.
pub trait SignalsDependencyDelegate {
    /// `GetSignalsPolicyScope()`.
    fn get_signals_policy_scope(&self) -> BTreeSet<PolicyScope>;
}

/// `device_signals::UserDelegate`.
pub trait UserDelegate {
    /// `IsAffiliated()`.
    fn is_affiliated(&self) -> bool;
    /// `IsManagedUser()`.
    fn is_managed_user(&self) -> bool;
    /// `IsSameUser(gaia_id)`.
    fn is_same_user(&self, gaia_id: &GaiaId) -> bool;
    /// `GetPolicyScopesNeedingSignals()`.
    fn get_policy_scopes_needing_signals(&self) -> BTreeSet<PolicyScope>;
}

/// The methods of `UserDelegate` that exist only on ChromeOS.
pub trait ChromeOsUserDelegate: UserDelegate {
    /// `IsSigninContext()`.
    fn is_signin_context(&self) -> bool;
}

/// The methods of `UserDelegate` that exist only on Android.
pub trait AndroidUserDelegate: UserDelegate {
    /// `GetPrimaryAccountGaiaId()`.
    fn get_primary_account_gaia_id(&self) -> GaiaId;
}

/// A delegate that is shared between the users of a device signals client.
pub type SharedUserDelegate = Rc<dyn UserDelegate>;
