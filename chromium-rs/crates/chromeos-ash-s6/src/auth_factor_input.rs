// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/cryptohome/auth_factor_input.h` and `.cc`.

use chromeos_ash_s2::auth_factor::AuthFactorType;
use chromeos_ash_s3::challenge_response_key::SignatureAlgorithm;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `cryptohome::AuthFactorInput::Password`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Password {
    /// `hashed_password`.
    pub hashed_password: String,
}

/// `cryptohome::AuthFactorInput::Pin`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pin {
    /// `hashed_pin`.
    pub hashed_pin: String,
}

/// `cryptohome::AuthFactorInput::RecoveryCreation`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryCreation {
    /// `pub_key`.
    pub pub_key: String,
    /// `user_gaia_id`.
    pub user_gaia_id: GaiaId,
    /// `device_user_id`.
    pub device_user_id: String,
    /// `ensure_fresh_recovery_id`.
    pub ensure_fresh_recovery_id: bool,
}

impl RecoveryCreation {
    /// The constructor with the four fields.
    pub fn new(
        pub_key: String,
        user_gaia_id: GaiaId,
        device_user_id: String,
        ensure_fresh_recovery_id: bool,
    ) -> Self {
        Self {
            pub_key,
            user_gaia_id,
            device_user_id,
            ensure_fresh_recovery_id,
        }
    }
}

/// `cryptohome::AuthFactorInput::RecoveryAuthentication`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecoveryAuthentication {
    /// `epoch_data`.
    pub epoch_data: String,
    /// `recovery_data`.
    pub recovery_data: String,
}

/// `cryptohome::AuthFactorInput::SmartCard`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmartCard {
    /// `signature_algorithms`.
    pub signature_algorithms: Vec<SignatureAlgorithm>,
    /// `key_delegate_dbus_service_name`.
    pub key_delegate_dbus_service_name: String,
}

impl SmartCard {
    /// The constructor with the two fields.
    pub fn new(
        signature_algorithms: Vec<SignatureAlgorithm>,
        key_delegate_dbus_service_name: String,
    ) -> Self {
        Self {
            signature_algorithms,
            key_delegate_dbus_service_name,
        }
    }
}

/// `cryptohome::AuthFactorInput::Kiosk`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kiosk;

/// `cryptohome::AuthFactorInput::LegacyFingerprint`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LegacyFingerprint;

/// `cryptohome::AuthFactorInput::Fingerprint`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fingerprint;

/// `cryptohome::AuthFactorInput::InputVariant`.
#[derive(Debug, PartialEq, Eq)]
pub enum InputVariant {
    Password(Password),
    Pin(Pin),
    RecoveryCreation(RecoveryCreation),
    RecoveryAuthentication(RecoveryAuthentication),
    SmartCard(SmartCard),
    Kiosk(Kiosk),
    LegacyFingerprint(LegacyFingerprint),
    Fingerprint(Fingerprint),
}

/// `cryptohome::AuthFactorInput`. It is not copied, as in C++.
#[derive(Debug, PartialEq, Eq)]
pub struct AuthFactorInput {
    /// `factor_input_`.
    factor_input: InputVariant,
}

impl AuthFactorInput {
    /// The constructor.
    pub fn new(input: InputVariant) -> Self {
        Self {
            factor_input: input,
        }
    }

    /// `GetType()`.
    ///
    /// # Panics
    ///
    /// Panics for `LegacyFingerprint` and `Fingerprint`: the C++ function has
    /// no case for them and reaches `NOTREACHED()`.
    pub fn get_type(&self) -> AuthFactorType {
        match &self.factor_input {
            InputVariant::Password(_) => AuthFactorType::Password,
            InputVariant::Pin(_) => AuthFactorType::Pin,
            InputVariant::Kiosk(_) => AuthFactorType::Kiosk,
            InputVariant::SmartCard(_) => AuthFactorType::SmartCard,
            InputVariant::RecoveryCreation(_) | InputVariant::RecoveryAuthentication(_) => {
                AuthFactorType::Recovery
            }
            InputVariant::LegacyFingerprint(_) | InputVariant::Fingerprint(_) => {
                panic!("GetType has no case for this input, as in C++")
            }
        }
    }

    /// `UsableForCreation()`: every type except recovery is usable. Recovery is
    /// usable only with the creation input.
    pub fn usable_for_creation(&self) -> bool {
        if self.get_type() != AuthFactorType::Recovery {
            return true;
        }
        matches!(self.factor_input, InputVariant::RecoveryCreation(_))
    }

    /// `UsableForAuthentication()`: every type except recovery is usable.
    /// Recovery is usable only with the authentication input.
    pub fn usable_for_authentication(&self) -> bool {
        if self.get_type() != AuthFactorType::Recovery {
            return true;
        }
        matches!(self.factor_input, InputVariant::RecoveryAuthentication(_))
    }

    /// `GetPasswordInput()`.
    ///
    /// # Panics
    ///
    /// Panics if the input is not a password, as `std::get` does in C++.
    pub fn get_password_input(&self) -> &Password {
        match &self.factor_input {
            InputVariant::Password(input) => input,
            _ => panic!("the input is not a password"),
        }
    }

    /// `GetPinInput()`.
    ///
    /// # Panics
    ///
    /// Panics if the input is not a PIN.
    pub fn get_pin_input(&self) -> &Pin {
        match &self.factor_input {
            InputVariant::Pin(input) => input,
            _ => panic!("the input is not a PIN"),
        }
    }

    /// `GetRecoveryCreationInput()`.
    ///
    /// # Panics
    ///
    /// Panics if the input is not a recovery creation input.
    pub fn get_recovery_creation_input(&self) -> &RecoveryCreation {
        match &self.factor_input {
            InputVariant::RecoveryCreation(input) => input,
            _ => panic!("the input is not a recovery creation input"),
        }
    }

    /// `GetRecoveryAuthenticationInput()`.
    ///
    /// # Panics
    ///
    /// Panics if the input is not a recovery authentication input.
    pub fn get_recovery_authentication_input(&self) -> &RecoveryAuthentication {
        match &self.factor_input {
            InputVariant::RecoveryAuthentication(input) => input,
            _ => panic!("the input is not a recovery authentication input"),
        }
    }

    /// `GetSmartCardInput()`.
    ///
    /// # Panics
    ///
    /// Panics if the input is not a smart card input.
    pub fn get_smart_card_input(&self) -> &SmartCard {
        match &self.factor_input {
            InputVariant::SmartCard(input) => input,
            _ => panic!("the input is not a smart card input"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_is_usable_only_with_its_own_input() {
        let creation = AuthFactorInput::new(InputVariant::RecoveryCreation(RecoveryCreation::new(
            "pub".to_string(),
            GaiaId::default(),
            "device".to_string(),
            true,
        )));
        assert_eq!(creation.get_type(), AuthFactorType::Recovery);
        assert!(creation.usable_for_creation());
        assert!(!creation.usable_for_authentication());

        let auth = AuthFactorInput::new(InputVariant::RecoveryAuthentication(
            RecoveryAuthentication::default(),
        ));
        assert_eq!(auth.get_type(), AuthFactorType::Recovery);
        assert!(!auth.usable_for_creation());
        assert!(auth.usable_for_authentication());
    }

    #[test]
    fn other_types_are_usable_for_both() {
        let password = AuthFactorInput::new(InputVariant::Password(Password {
            hashed_password: "h".to_string(),
        }));
        assert_eq!(password.get_type(), AuthFactorType::Password);
        assert!(password.usable_for_creation());
        assert!(password.usable_for_authentication());
        assert_eq!(password.get_password_input().hashed_password, "h");
        let kiosk = AuthFactorInput::new(InputVariant::Kiosk(Kiosk));
        assert_eq!(kiosk.get_type(), AuthFactorType::Kiosk);
        assert!(kiosk.usable_for_creation() && kiosk.usable_for_authentication());
    }

    #[test]
    #[should_panic(expected = "GetType has no case")]
    fn get_type_of_fingerprint_panics_as_in_cpp() {
        let fingerprint = AuthFactorInput::new(InputVariant::Fingerprint(Fingerprint));
        let _ = fingerprint.get_type();
    }

    #[test]
    #[should_panic]
    fn wrong_getter_panics() {
        let pin = AuthFactorInput::new(InputVariant::Pin(Pin::default()));
        let _ = pin.get_password_input();
    }
}
