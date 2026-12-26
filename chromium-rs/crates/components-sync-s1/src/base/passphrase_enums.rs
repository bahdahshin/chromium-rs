// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/passphrase_enums.h` and `.cc`.

use chromium_base::feature::FeatureList;
use chromium_proto::components::sync::protocol::nigori_specifics::{
    NigoriSpecifics_KeyDerivationMethod, NigoriSpecifics_PassphraseType,
};
use chromium_proto::wire::EnumType;

use super::features::SYNC_DISALLOW_IMPLICIT_PASSPHRASE;

/// The kinds of passphrase that protect the Nigori keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PassphraseType {
    /// GAIA-based passphrase (deprecated). Some code paths use this value as a
    /// synonym for an unknown passphrase type.
    ImplicitPassphrase = 0,
    /// Keystore passphrase.
    KeystorePassphrase = 1,
    /// Frozen GAIA passphrase.
    FrozenImplicitPassphrase = 2,
    /// User-provided passphrase.
    CustomPassphrase = 3,
    /// Trusted-vault passphrase.
    TrustedVaultPassphrase = 4,
}

impl PassphraseType {
    /// Alias used by the UMA macros to deduce the correct boundary value.
    pub const MAX_VALUE: Self = Self::TrustedVaultPassphrase;
}

/// `IsExplicitPassphrase`.
pub fn is_explicit_passphrase(passphrase_type: PassphraseType) -> bool {
    match passphrase_type {
        PassphraseType::ImplicitPassphrase
        | PassphraseType::KeystorePassphrase
        | PassphraseType::TrustedVaultPassphrase => false,
        PassphraseType::FrozenImplicitPassphrase | PassphraseType::CustomPassphrase => true,
    }
}

/// `ProtoPassphraseInt32ToProtoEnum`. An unknown number gives `UNKNOWN`. An
/// implicit passphrase gives `UNKNOWN` too when
/// `SyncDisallowImplicitPassphrase` is enabled in `features`.
pub fn proto_passphrase_int32_to_proto_enum(
    passphrase_type: i32,
    features: &FeatureList,
) -> NigoriSpecifics_PassphraseType {
    if passphrase_type == NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE.0
        && features.is_enabled(&SYNC_DISALLOW_IMPLICIT_PASSPHRASE)
    {
        return NigoriSpecifics_PassphraseType::UNKNOWN;
    }
    let value = NigoriSpecifics_PassphraseType(passphrase_type);
    if value.is_valid() {
        value
    } else {
        NigoriSpecifics_PassphraseType::UNKNOWN
    }
}

/// `ProtoPassphraseInt32ToEnum`. `None` for a value this version does not know,
/// which is a protocol violation or a value from a newer version.
pub fn proto_passphrase_int32_to_enum(
    passphrase_type: i32,
    features: &FeatureList,
) -> Option<PassphraseType> {
    match proto_passphrase_int32_to_proto_enum(passphrase_type, features) {
        NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE => {
            Some(PassphraseType::ImplicitPassphrase)
        }
        NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE => {
            Some(PassphraseType::KeystorePassphrase)
        }
        NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE => Some(PassphraseType::CustomPassphrase),
        NigoriSpecifics_PassphraseType::FROZEN_IMPLICIT_PASSPHRASE => {
            Some(PassphraseType::FrozenImplicitPassphrase)
        }
        NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE => {
            Some(PassphraseType::TrustedVaultPassphrase)
        }
        // UNKNOWN is either a value from a newer version, or a field that was
        // populated with UNKNOWN, which is a protocol violation.
        _ => None,
    }
}

/// `EnumPassphraseTypeToProto`.
pub fn enum_passphrase_type_to_proto(
    passphrase_type: PassphraseType,
) -> NigoriSpecifics_PassphraseType {
    match passphrase_type {
        PassphraseType::ImplicitPassphrase => NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE,
        PassphraseType::KeystorePassphrase => NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE,
        PassphraseType::CustomPassphrase => NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE,
        PassphraseType::FrozenImplicitPassphrase => {
            NigoriSpecifics_PassphraseType::FROZEN_IMPLICIT_PASSPHRASE
        }
        PassphraseType::TrustedVaultPassphrase => {
            NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE
        }
    }
}

/// How the Nigori keys are derived from the passphrase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeyDerivationMethod {
    /// PBKDF2-HMAC-SHA1 with 1003 iterations.
    Pbkdf2HmacSha1_1003 = 0,
    /// scrypt with N = 2^13, r = 8, p = 11 and random salt.
    Scrypt8192_8_11 = 1,
}

/// `ProtoKeyDerivationMethodToEnum`. `None` for a method that this version
/// does not know.
pub fn proto_key_derivation_method_to_enum(method: i32) -> Option<KeyDerivationMethod> {
    debug_assert!(method >= 0);
    match NigoriSpecifics_KeyDerivationMethod(method) {
        // UNSPECIFIED is the default. It comes from an old client (before M70),
        // and those clients all use PBKDF2.
        NigoriSpecifics_KeyDerivationMethod::UNSPECIFIED
        | NigoriSpecifics_KeyDerivationMethod::PBKDF2_HMAC_SHA1_1003 => {
            Some(KeyDerivationMethod::Pbkdf2HmacSha1_1003)
        }
        NigoriSpecifics_KeyDerivationMethod::SCRYPT_8192_8_11 => {
            Some(KeyDerivationMethod::Scrypt8192_8_11)
        }
        // A method added in a newer version of Chrome.
        _ => None,
    }
}

/// `EnumKeyDerivationMethodToProto`.
pub fn enum_key_derivation_method_to_proto(
    method: KeyDerivationMethod,
) -> NigoriSpecifics_KeyDerivationMethod {
    match method {
        KeyDerivationMethod::Pbkdf2HmacSha1_1003 => {
            NigoriSpecifics_KeyDerivationMethod::PBKDF2_HMAC_SHA1_1003
        }
        KeyDerivationMethod::Scrypt8192_8_11 => {
            NigoriSpecifics_KeyDerivationMethod::SCRYPT_8192_8_11
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_implicit_disallowed() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&SYNC_DISALLOW_IMPLICIT_PASSPHRASE, true);
        features
    }

    #[test]
    fn proto_passphrase_int32_conversion_with_implicit_disallowed() {
        let features = with_implicit_disallowed();
        let unknown = NigoriSpecifics_PassphraseType::UNKNOWN.0;
        assert_eq!(
            NigoriSpecifics_PassphraseType::UNKNOWN,
            proto_passphrase_int32_to_proto_enum(unknown, &features)
        );
        assert_eq!(None, proto_passphrase_int32_to_enum(unknown, &features));
        let implicit = NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE.0;
        assert_eq!(
            NigoriSpecifics_PassphraseType::UNKNOWN,
            proto_passphrase_int32_to_proto_enum(implicit, &features)
        );
        assert_eq!(None, proto_passphrase_int32_to_enum(implicit, &features));
        let keystore = NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE.0;
        assert_eq!(
            NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE,
            proto_passphrase_int32_to_proto_enum(keystore, &features)
        );
        assert_eq!(
            Some(PassphraseType::KeystorePassphrase),
            proto_passphrase_int32_to_enum(keystore, &features)
        );
        let frozen = NigoriSpecifics_PassphraseType::FROZEN_IMPLICIT_PASSPHRASE.0;
        assert_eq!(
            NigoriSpecifics_PassphraseType::FROZEN_IMPLICIT_PASSPHRASE,
            proto_passphrase_int32_to_proto_enum(frozen, &features)
        );
        assert_eq!(
            Some(PassphraseType::FrozenImplicitPassphrase),
            proto_passphrase_int32_to_enum(frozen, &features)
        );
        let custom = NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE.0;
        assert_eq!(
            NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE,
            proto_passphrase_int32_to_proto_enum(custom, &features)
        );
        assert_eq!(
            Some(PassphraseType::CustomPassphrase),
            proto_passphrase_int32_to_enum(custom, &features)
        );
        let trusted = NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE.0;
        assert_eq!(
            NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE,
            proto_passphrase_int32_to_proto_enum(trusted, &features)
        );
        assert_eq!(
            Some(PassphraseType::TrustedVaultPassphrase),
            proto_passphrase_int32_to_enum(trusted, &features)
        );
        assert_eq!(
            NigoriSpecifics_PassphraseType::UNKNOWN,
            proto_passphrase_int32_to_proto_enum(trusted + 1, &features)
        );
        assert_eq!(None, proto_passphrase_int32_to_enum(trusted + 1, &features));
    }

    #[test]
    fn proto_passphrase_int32_conversion_with_implicit_allowed() {
        let features = FeatureList::default();
        let implicit = NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE.0;
        assert_eq!(
            NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE,
            proto_passphrase_int32_to_proto_enum(implicit, &features)
        );
        assert_eq!(
            Some(PassphraseType::ImplicitPassphrase),
            proto_passphrase_int32_to_enum(implicit, &features)
        );
    }

    #[test]
    fn explicit_passphrases_are_custom_and_frozen() {
        assert!(is_explicit_passphrase(PassphraseType::CustomPassphrase));
        assert!(is_explicit_passphrase(
            PassphraseType::FrozenImplicitPassphrase
        ));
        assert!(!is_explicit_passphrase(PassphraseType::KeystorePassphrase));
        assert!(!is_explicit_passphrase(
            PassphraseType::TrustedVaultPassphrase
        ));
        assert!(!is_explicit_passphrase(PassphraseType::ImplicitPassphrase));
    }

    #[test]
    fn passphrase_type_round_trips_through_proto() {
        for passphrase_type in [
            PassphraseType::ImplicitPassphrase,
            PassphraseType::KeystorePassphrase,
            PassphraseType::FrozenImplicitPassphrase,
            PassphraseType::CustomPassphrase,
            PassphraseType::TrustedVaultPassphrase,
        ] {
            let proto = enum_passphrase_type_to_proto(passphrase_type);
            let features = FeatureList::default();
            assert_eq!(
                Some(passphrase_type),
                proto_passphrase_int32_to_enum(proto.0, &features)
            );
        }
    }

    #[test]
    fn key_derivation_method_conversions() {
        let unspecified = NigoriSpecifics_KeyDerivationMethod::UNSPECIFIED.0;
        assert_eq!(
            Some(KeyDerivationMethod::Pbkdf2HmacSha1_1003),
            proto_key_derivation_method_to_enum(unspecified)
        );
        assert_eq!(
            Some(KeyDerivationMethod::Scrypt8192_8_11),
            proto_key_derivation_method_to_enum(
                NigoriSpecifics_KeyDerivationMethod::SCRYPT_8192_8_11.0
            )
        );
        assert_eq!(None, proto_key_derivation_method_to_enum(99));
        assert_eq!(
            NigoriSpecifics_KeyDerivationMethod::SCRYPT_8192_8_11,
            enum_key_derivation_method_to_proto(KeyDerivationMethod::Scrypt8192_8_11)
        );
    }
}
