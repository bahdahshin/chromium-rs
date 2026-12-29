// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/cryptohome/cryptohome_parameters.{h,cc}`.
//!
//! Differences from the C++:
//! - `GetCryptohomeId()` is in `cryptohome_util.h`, which is in no crate. The
//!   functions that call it take it as a parameter.
//! - `cryptohome::AccountIdentifier` is a protobuf message in `key.pb.h`. No
//!   crate has it. [`AccountIdentifier`] is a plain struct with the one field
//!   that the C++ sets. The other fields of the message are not here.
//! - `known_user.h` is not used by these functions, so it is not ported.
//! - Secrets and keys are `Vec<u8>`. C++ `std::string` may hold any bytes.
//! - `KeyDefinition::operator==` does not compare `secret`, as in the C++.
//!   It compares challenge-response keys by public key and signature
//!   algorithms, as `ash::ChallengeResponseKey::operator==` does.

use chromeos_ash_s2::cryptohome_common_types::KeyLabel;
use chromeos_ash_s3::challenge_response_key::ChallengeResponseKey;
use components_user_manager_s1::account_id::AccountId;

/// `AuthKeyPrivileges::PRIV_ADD`.
pub const PRIV_ADD: i32 = 1 << 1;
/// `AuthKeyPrivileges::PRIV_REMOVE`.
pub const PRIV_REMOVE: i32 = 1 << 2;
/// `AuthKeyPrivileges::PRIV_MIGRATE`.
pub const PRIV_MIGRATE: i32 = 1 << 3;
/// `AuthKeyPrivileges::PRIV_DEFAULT`.
pub const PRIV_DEFAULT: i32 = PRIV_ADD | PRIV_REMOVE | PRIV_MIGRATE;

/// `cryptohome::Identification`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Identification {
    id: String,
}

impl Identification {
    /// `Identification(const AccountId& account_id)`. `get_cryptohome_id` is
    /// `GetCryptohomeId()`.
    pub fn from_account_id(
        account_id: &AccountId,
        get_cryptohome_id: impl FnOnce(&AccountId) -> String,
    ) -> Self {
        Self {
            id: get_cryptohome_id(account_id),
        }
    }

    /// `Identification::FromString()`. For migration only, as in the C++.
    pub fn from_string(id: &str) -> Self {
        Self { id: id.to_owned() }
    }

    /// `id()`.
    pub fn id(&self) -> &str {
        &self.id
    }
}

/// A stand-in for the `cryptohome::AccountIdentifier` protobuf message. Only
/// `account_id` is here, the one field the C++ sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountIdentifier {
    pub account_id: String,
}

/// `CreateAccountIdentifierFromAccountId()`.
pub fn create_account_identifier_from_account_id(
    id: &AccountId,
    get_cryptohome_id: impl FnOnce(&AccountId) -> String,
) -> AccountIdentifier {
    AccountIdentifier {
        account_id: get_cryptohome_id(id),
    }
}

/// `CreateAccountIdentifierFromIdentification()`.
pub fn create_account_identifier_from_identification(id: &Identification) -> AccountIdentifier {
    AccountIdentifier {
        account_id: id.id().to_owned(),
    }
}

/// `KeyDefinition::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyType {
    /// `TYPE_PASSWORD`. The secret is in `secret`, and the challenge-response
    /// keys are empty.
    #[default]
    Password = 0,
    /// `TYPE_CHALLENGE_RESPONSE`. The keys are in `challenge_response_keys`,
    /// and the secret is empty.
    ChallengeResponse = 1,
    /// `TYPE_PUBLIC_MOUNT`. Kiosk sessions. The key has no secret.
    PublicMount = 3,
}

/// `KeyDefinition::ProviderData`: opaque metadata stored with a key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderData {
    pub name: String,
    /// `std::unique_ptr<int64_t> number`.
    pub number: Option<i64>,
    /// `std::unique_ptr<std::string> bytes`.
    pub bytes: Option<Vec<u8>>,
}

impl ProviderData {
    /// `ProviderData(const std::string& name)`.
    pub fn with_name(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            ..Self::default()
        }
    }

    /// `ProviderData(const std::string& name, int64_t number)`.
    pub fn with_number(name: &str, number: i64) -> Self {
        Self {
            name: name.to_owned(),
            number: Some(number),
            bytes: None,
        }
    }

    /// `ProviderData(const std::string& name, const std::string& bytes)`.
    pub fn with_bytes(name: &str, bytes: &[u8]) -> Self {
        Self {
            name: name.to_owned(),
            number: None,
            bytes: Some(bytes.to_vec()),
        }
    }
}

/// `KeyDefinition::Policy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    pub low_entropy_credential: bool,
    pub auth_locked: bool,
}

/// `cryptohome::KeyDefinition`.
#[derive(Clone, Debug, Default)]
pub struct KeyDefinition {
    /// The C++ field `type`.
    pub key_type: KeyType,
    pub label: KeyLabel,
    /// Combination of the `PRIV_*` values.
    pub privileges: i32,
    pub policy: Policy,
    pub revision: i32,
    pub secret: Vec<u8>,
    pub challenge_response_keys: Vec<ChallengeResponseKey>,
    pub provider_data: Vec<ProviderData>,
}

/// `ash::ChallengeResponseKey::operator==`, applied to each element of a
/// `std::vector`, as `std::vector::operator==` does.
fn challenge_response_keys_equal(a: &[ChallengeResponseKey], b: &[ChallengeResponseKey]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.public_key_spki_der == y.public_key_spki_der
                && x.signature_algorithms == y.signature_algorithms
        })
}

impl KeyDefinition {
    /// `KeyDefinition::CreateForPassword()`. The type is `Password`.
    pub fn create_for_password(secret: &[u8], label: KeyLabel, privileges: i32) -> Self {
        Self {
            key_type: KeyType::Password,
            label,
            privileges,
            secret: secret.to_vec(),
            ..Self::default()
        }
    }

    /// `KeyDefinition::CreateForChallengeResponse()`. The type is
    /// `ChallengeResponse`.
    pub fn create_for_challenge_response(
        challenge_response_keys: &[ChallengeResponseKey],
        label: KeyLabel,
        privileges: i32,
    ) -> Self {
        Self {
            key_type: KeyType::ChallengeResponse,
            label,
            privileges,
            challenge_response_keys: challenge_response_keys.to_vec(),
            ..Self::default()
        }
    }
}

impl PartialEq for KeyDefinition {
    /// `KeyDefinition::operator==`. The secret is not compared.
    fn eq(&self, other: &Self) -> bool {
        self.key_type == other.key_type
            && self.label == other.label
            && self.privileges == other.privileges
            && self.policy == other.policy
            && self.revision == other.revision
            && challenge_response_keys_equal(
                &self.challenge_response_keys,
                &other.challenge_response_keys,
            )
            && self.provider_data.len() == other.provider_data.len()
            && self
                .provider_data
                .iter()
                .zip(&other.provider_data)
                .all(|(a, b)| a == b)
    }
}

/// `cryptohome::Authorization`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Authorization {
    pub key: Vec<u8>,
    pub label: KeyLabel,
}

impl Authorization {
    /// `Authorization(const std::string& key, const KeyLabel& label)`.
    pub fn new(key: &[u8], label: KeyLabel) -> Self {
        Self {
            key: key.to_vec(),
            label,
        }
    }

    /// `Authorization(const KeyDefinition& key)`. The key is the secret.
    pub fn from_key_definition(key_def: &KeyDefinition) -> Self {
        Self {
            key: key_def.secret.clone(),
            label: key_def.label.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(value: &str) -> KeyLabel {
        KeyLabel::new(value.to_owned())
    }

    fn crk(spki: &[u8]) -> ChallengeResponseKey {
        ChallengeResponseKey {
            public_key_spki_der: spki.to_vec(),
            ..ChallengeResponseKey::default()
        }
    }

    #[test]
    fn privileges_have_the_c_values() {
        assert_eq!(PRIV_ADD, 2);
        assert_eq!(PRIV_REMOVE, 4);
        assert_eq!(PRIV_MIGRATE, 8);
        assert_eq!(PRIV_DEFAULT, 14);
    }

    #[test]
    fn identification_from_string_and_order() {
        let a = Identification::from_string("a");
        let b = Identification::from_string("b");
        assert!(a < b);
        assert_eq!(a, Identification::from_string("a"));
        assert_eq!(a.id(), "a");
        assert_eq!(Identification::default().id(), "");
    }

    #[test]
    fn create_for_password_sets_the_fields() {
        let key = KeyDefinition::create_for_password(b"secret", label("l"), PRIV_DEFAULT);
        assert_eq!(key.key_type, KeyType::Password);
        assert_eq!(key.label, label("l"));
        assert_eq!(key.privileges, PRIV_DEFAULT);
        assert_eq!(key.secret, b"secret");
        assert!(key.challenge_response_keys.is_empty());
    }

    #[test]
    fn create_for_challenge_response_sets_the_fields() {
        let keys = [crk(b"spki")];
        let key = KeyDefinition::create_for_challenge_response(&keys, label("c"), PRIV_ADD);
        assert_eq!(key.key_type, KeyType::ChallengeResponse);
        assert_eq!(key.challenge_response_keys.len(), 1);
        assert!(key.secret.is_empty());
    }

    #[test]
    fn equality_ignores_the_secret() {
        let a = KeyDefinition::create_for_password(b"one", label("l"), PRIV_ADD);
        let b = KeyDefinition::create_for_password(b"two", label("l"), PRIV_ADD);
        assert!(a == b);
        let c = KeyDefinition::create_for_password(b"one", label("m"), PRIV_ADD);
        assert!(a != c);
    }

    #[test]
    fn equality_compares_provider_data_in_order() {
        let mut a = KeyDefinition::default();
        a.provider_data.push(ProviderData::with_number("n", 7));
        let mut b = a.clone();
        assert!(a == b);
        b.provider_data.push(ProviderData::with_name("x"));
        assert!(a != b);
        let mut c = a.clone();
        c.provider_data = vec![ProviderData::with_bytes("n", b"7")];
        assert!(a != c);
    }

    #[test]
    fn equality_compares_challenge_response_keys_without_extension_id() {
        let mut a = KeyDefinition::create_for_challenge_response(&[crk(b"k")], label("l"), 0);
        let mut b = a.clone();
        if let Some(key) = b.challenge_response_keys.first_mut() {
            key.extension_id = "other".to_owned();
        }
        assert!(a == b);
        a.challenge_response_keys.clear();
        assert!(a != b);
    }

    #[test]
    fn authorization_takes_the_secret_of_the_key() {
        let key = KeyDefinition::create_for_password(b"pw", label("l"), 0);
        let auth = Authorization::from_key_definition(&key);
        assert_eq!(auth, Authorization::new(b"pw", label("l")));
    }

    #[test]
    fn account_identifiers_carry_the_cryptohome_id() {
        let id = Identification::from_string("cid");
        assert_eq!(
            create_account_identifier_from_identification(&id).account_id,
            "cid"
        );
    }
}
