// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/session_auth_factors.h`
//! and `session_auth_factors.cc`.
//!
//! The class holds either the legacy keys or the session factors, and the
//! C++ `DCHECK`s say which one is in use. Here the two constructors are
//! [`SessionAuthFactors::from_keys`] and [`SessionAuthFactors::from_factors`].

use chromeos_ash_s1::cryptohome_key_constants::{
    CRYPTOHOME_GAIA_KEY_LABEL, CRYPTOHOME_GAIA_KEY_LEGACY_LABEL_PREFIX,
    CRYPTOHOME_LOCAL_PASSWORD_KEY_LABEL, CRYPTOHOME_PIN_LABEL,
};
use chromeos_ash_s12::cryptohome_parameters::{KeyDefinition, KeyType};
use chromeos_ash_s2::auth_factor::{AuthFactor, AuthFactorType};
use chromeos_ash_s2::cryptohome_common_types::KeyLabel;

/// `ash::SessionAuthFactors`. Only one of the two lists is filled.
#[derive(Clone, Debug, Default)]
pub struct SessionAuthFactors {
    /// `keys_`: the legacy keys, sorted by label.
    keys: Vec<KeyDefinition>,
    /// `session_factors_`: the factors, sorted by label.
    session_factors: Vec<AuthFactor>,
}

impl SessionAuthFactors {
    /// `SessionAuthFactors(std::vector<cryptohome::KeyDefinition> keys)`. The keys
    /// are sorted by label, so that ties, such as the choice among the legacy keys
    /// in `find_online_password_key`, do not depend on the input order.
    pub fn from_keys(mut keys: Vec<KeyDefinition>) -> Self {
        keys.sort_by(|lhs, rhs| lhs.label.value().cmp(rhs.label.value()));
        Self {
            keys,
            session_factors: Vec::new(),
        }
    }

    /// `SessionAuthFactors(std::vector<cryptohome::AuthFactor> session_factors)`.
    /// The factors are sorted by label, as the keys are.
    pub fn from_factors(mut session_factors: Vec<AuthFactor>) -> Self {
        session_factors
            .sort_by(|lhs, rhs| lhs.r#ref().label().value().cmp(rhs.r#ref().label().value()));
        Self {
            keys: Vec::new(),
            session_factors,
        }
    }

    /// `FindOnlinePasswordKey()`: the metadata of the password key that is the
    /// online one. That is the key with the GAIA label, or else the first
    /// password key with the legacy GAIA prefix.
    pub fn find_online_password_key(&self) -> Option<&KeyDefinition> {
        debug_assert!(self.session_factors.is_empty());
        if let Some(key) = self
            .keys
            .iter()
            .find(|key| key.label.value() == CRYPTOHOME_GAIA_KEY_LABEL)
        {
            return Some(key);
        }
        self.keys.iter().find(|key| {
            key.label
                .value()
                .starts_with(CRYPTOHOME_GAIA_KEY_LEGACY_LABEL_PREFIX)
                && key.key_type == KeyType::Password
        })
    }

    /// `FindKioskKey()`: the first public mount key.
    pub fn find_kiosk_key(&self) -> Option<&KeyDefinition> {
        debug_assert!(self.session_factors.is_empty());
        self.keys
            .iter()
            .find(|key| key.key_type == KeyType::PublicMount)
    }

    /// `HasPasswordKey(label)`: whether a password key has the label.
    pub fn has_password_key(&self, label: &str) -> bool {
        debug_assert!(self.session_factors.is_empty());
        debug_assert_ne!(label, CRYPTOHOME_PIN_LABEL);
        self.keys
            .iter()
            .any(|key| key.key_type == KeyType::Password && key.label.value() == label)
    }

    /// `HasSinglePasswordFactor()`: whether exactly one of the factors is a
    /// password factor with the GAIA label, the local password label or the
    /// legacy GAIA prefix.
    ///
    /// # Panics
    ///
    /// Panics if the legacy keys are in use, as the C++ `CHECK` does.
    pub fn has_single_password_factor(&self) -> bool {
        assert!(self.keys.is_empty());
        let passwords = self
            .session_factors
            .iter()
            .filter(|factor| {
                if factor.r#ref().r#type() != AuthFactorType::Password {
                    return false;
                }
                let label = factor.r#ref().label().value();
                label == CRYPTOHOME_GAIA_KEY_LABEL
                    || label == CRYPTOHOME_LOCAL_PASSWORD_KEY_LABEL
                    || label.starts_with(CRYPTOHOME_GAIA_KEY_LEGACY_LABEL_PREFIX)
            })
            .count();
        passwords == 1
    }

    /// `FindPinKey()`: the password key that has low entropy, which is the PIN.
    pub fn find_pin_key(&self) -> Option<&KeyDefinition> {
        debug_assert!(self.session_factors.is_empty());
        self.keys.iter().find(|key| {
            if key.key_type == KeyType::Password && key.policy.low_entropy_credential {
                debug_assert_eq!(key.label.value(), CRYPTOHOME_PIN_LABEL);
                return true;
            }
            false
        })
    }

    /// `FindFactorByType(type)`: the first factor of the type.
    pub fn find_factor_by_type(&self, factor_type: AuthFactorType) -> Option<&AuthFactor> {
        debug_assert!(self.keys.is_empty());
        self.session_factors
            .iter()
            .find(|factor| factor.r#ref().r#type() == factor_type)
    }

    /// `FindOnlinePasswordFactor()`: the password factor with the GAIA label, or
    /// with the legacy GAIA prefix.
    pub fn find_online_password_factor(&self) -> Option<&AuthFactor> {
        debug_assert!(self.keys.is_empty());
        self.session_factors.iter().find(|factor| {
            if factor.r#ref().r#type() != AuthFactorType::Password {
                return false;
            }
            let label = factor.r#ref().label().value();
            label == CRYPTOHOME_GAIA_KEY_LABEL
                || label.starts_with(CRYPTOHOME_GAIA_KEY_LEGACY_LABEL_PREFIX)
        })
    }

    /// `FindLocalPasswordFactor()`: the password factor with the local label.
    pub fn find_local_password_factor(&self) -> Option<&AuthFactor> {
        self.find_password_factor(&KeyLabel::new(
            CRYPTOHOME_LOCAL_PASSWORD_KEY_LABEL.to_owned(),
        ))
    }

    /// `FindAnyPasswordFactor()`: the online password factor, or else the local.
    pub fn find_any_password_factor(&self) -> Option<&AuthFactor> {
        if let Some(gaia) = self.find_online_password_factor() {
            return Some(gaia);
        }
        self.find_local_password_factor()
    }

    /// `FindPasswordFactor(label)`: the password factor with the label.
    pub fn find_password_factor(&self, label: &KeyLabel) -> Option<&AuthFactor> {
        debug_assert!(self.keys.is_empty());
        debug_assert_ne!(label.value(), CRYPTOHOME_PIN_LABEL);
        self.session_factors.iter().find(|factor| {
            factor.r#ref().r#type() == AuthFactorType::Password && factor.r#ref().label() == label
        })
    }

    /// `FindKioskFactor()`.
    pub fn find_kiosk_factor(&self) -> Option<&AuthFactor> {
        debug_assert!(self.keys.is_empty());
        self.find_factor_by_type(AuthFactorType::Kiosk)
    }

    /// `FindPinFactor()`.
    pub fn find_pin_factor(&self) -> Option<&AuthFactor> {
        debug_assert!(self.keys.is_empty());
        self.find_factor_by_type(AuthFactorType::Pin)
    }

    /// `FindRecoveryFactor()`.
    pub fn find_recovery_factor(&self) -> Option<&AuthFactor> {
        debug_assert!(self.keys.is_empty());
        self.find_factor_by_type(AuthFactorType::Recovery)
    }

    /// `FindSmartCardFactor()`.
    pub fn find_smart_card_factor(&self) -> Option<&AuthFactor> {
        debug_assert!(self.keys.is_empty());
        self.find_factor_by_type(AuthFactorType::SmartCard)
    }

    /// `GetSessionFactors()`: the type of each factor, in the sorted order.
    pub fn get_session_factors(&self) -> Vec<AuthFactorType> {
        self.session_factors
            .iter()
            .map(|factor| factor.r#ref().r#type())
            .collect()
    }

    /// `GetFactorLabelsByType(type)`: the labels of the factors of the type.
    pub fn get_factor_labels_by_type(&self, factor_type: AuthFactorType) -> Vec<KeyLabel> {
        self.session_factors
            .iter()
            .filter(|factor| factor.r#ref().r#type() == factor_type)
            .map(|factor| factor.r#ref().label().clone())
            .collect()
    }
}
