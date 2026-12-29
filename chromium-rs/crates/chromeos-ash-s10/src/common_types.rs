// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/public/common_types.h`: types that the
//! authentication parts share.
//!
//! `UserContext` is in no crate of this port, so `BorrowContextCallback` takes it as
//! the type parameter `U`.

use std::collections::BTreeSet;

use components_user_manager_s1::account_id::AccountId;

/// `ash::AuthProofToken`. The token proves that the user authenticated. It can be
/// passed between components, and it gets the authenticated user context from
/// `AuthSessionStorage`.
pub type AuthProofToken = String;

/// `ash::AuthPurpose`: why authentication is needed. The values are persisted in
/// LocalState, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AuthPurpose {
    /// Authentication to sign in.
    Login = 0,
    /// Access to a section of os://settings.
    AuthSettings = 1,
    /// Removing the lock screen.
    ScreenUnlock = 2,
    /// Local user verification in the WebAuthN flow, where the device is the FIDO2
    /// authenticator.
    WebAuthN = 3,
    /// Local user verification, for example in the Chrome password manager.
    UserVerification = 4,
}

/// `ash::AshAuthFactor`: the authentication factors that can be used for interactive
/// authentication in Ash. These are not the cryptohome factors. The values are
/// persisted in LocalState, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AshAuthFactor {
    GaiaPassword = 0,
    CryptohomePin = 1,
    SmartCard = 2,
    SmartUnlock = 3,
    Recovery = 4,
    LegacyPin = 5,
    LegacyFingerprint = 6,
    LocalPassword = 7,
    /// The unshipped CryptohomeFingerprintEngine stub was removed; the value is kept
    /// because the values are persisted.
    Fingerprint = 8,
}

impl AshAuthFactor {
    /// `kMaxValue` of the C++ enum: the last factor.
    pub const MAX_VALUE: AshAuthFactor = AshAuthFactor::Fingerprint;
}

/// `ash::AuthFactorsSet`: the set of factors. `base::EnumSet` is a `BTreeSet` here.
pub type AuthFactorsSet = BTreeSet<AshAuthFactor>;

/// `ash::AuthHubMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthHubMode {
    /// The state before initialization.
    None,
    /// The login screen, with no profile data.
    LoginScreen,
    /// In session (including the lock screen): the user is fixed, but the purposes
    /// can change.
    InSession,
}

/// `ash::AuthAttemptVector`: an account and the purpose of an authentication attempt.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthAttemptVector {
    pub account: AccountId,
    pub purpose: AuthPurpose,
}

/// `ash::BorrowContextCallback`. `U` is the `UserContext` type.
pub type BorrowContextCallback<U> = Box<dyn FnOnce(Box<U>)>;

/// `ash::LocalAuthFactorsComplexity`: the values of the policy of the same name. The
/// values are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LocalAuthFactorsComplexity {
    None = 1,
    Low = 2,
    Medium = 3,
    High = 4,
}

impl LocalAuthFactorsComplexity {
    /// `kMaxValue` of the C++ enum: the last value.
    pub const MAX_VALUE: LocalAuthFactorsComplexity = LocalAuthFactorsComplexity::High;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_persisted_as_before() {
        assert_eq!(0, AuthPurpose::Login as i32);
        assert_eq!(4, AuthPurpose::UserVerification as i32);
        assert_eq!(8, AshAuthFactor::Fingerprint as i32);
        assert_eq!(1, LocalAuthFactorsComplexity::None as i32);
        assert_eq!(4, LocalAuthFactorsComplexity::High as i32);
        assert_eq!(AshAuthFactor::Fingerprint, AshAuthFactor::MAX_VALUE);
        assert_eq!(
            LocalAuthFactorsComplexity::High,
            LocalAuthFactorsComplexity::MAX_VALUE
        );
    }

    #[test]
    fn auth_factors_set_orders_by_value() {
        let set: AuthFactorsSet = [AshAuthFactor::Fingerprint, AshAuthFactor::GaiaPassword]
            .into_iter()
            .collect();
        assert_eq!(
            vec![AshAuthFactor::GaiaPassword, AshAuthFactor::Fingerprint],
            set.into_iter().collect::<Vec<_>>()
        );
    }
}
