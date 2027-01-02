// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_key.{h,cc}`.
//!
//! `chromium-proto` does not have `cryptauth_common.proto`, so the enum
//! `cryptauthv2::KeyType` of that file is written here with its values.

use chromeos_ash_s40::value_string_encoding::{decode_from_value_string, encode_as_value_string};
use chromium_base::strings::base64url_encode;
use chromium_base::value::{Dict, Value};
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::sha256_hash;

const HANDLE_DICT_KEY: &str = "handle";
const STATUS_DICT_KEY: &str = "status";
const TYPE_DICT_KEY: &str = "type";
const SYMMETRIC_KEY_DICT_KEY: &str = "symmetric_key";
const PUBLIC_KEY_DICT_KEY: &str = "public_key";
const PRIVATE_KEY_DICT_KEY: &str = "private_key";

/// `cryptauthv2::KeyType`, from `cryptauth_common.proto`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyType {
    /// Default value. Not to be used.
    Unspecified = 0,
    /// A 16-byte random byte string.
    Raw128 = 1,
    /// A 32-byte random byte string.
    Raw256 = 2,
    /// Curve25519.
    Curve25519 = 3,
    /// P256.
    P256 = 4,
    /// A custom key type.
    Custom = 127,
}

impl KeyType {
    /// `KeyType_IsValid`: the integer is one of the defined values.
    pub fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Unspecified),
            1 => Some(Self::Raw128),
            2 => Some(Self::Raw256),
            3 => Some(Self::Curve25519),
            4 => Some(Self::P256),
            127 => Some(Self::Custom),
            _ => None,
        }
    }

    /// The proto value of the type.
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

/// `CryptAuthKey::Status`. The C++ casts any integer to this enum, so the
/// port keeps the integer: `ACTIVE` is 0 and `INACTIVE` is 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Status(i32);

impl Status {
    /// The key should be used.
    pub const ACTIVE: Status = Status(0);
    /// The key should be kept for possible future activation, but not used.
    pub const INACTIVE: Status = Status(1);

    /// The status with the integer value `value`.
    pub fn from_i32(value: i32) -> Self {
        Self(value)
    }

    /// The integer value of the status.
    pub fn as_i32(self) -> i32 {
        self.0
    }
}

/// A key managed by CryptAuth, or an ephemeral key such as a Diffie-Hellman
/// key pair.
///
/// Symmetric keys have `symmetric_key`; asymmetric keys have `public_key` and
/// `private_key`. The other fields are empty where they do not apply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CryptAuthKey {
    symmetric_key: Vec<u8>,
    public_key: Vec<u8>,
    private_key: Vec<u8>,
    status: Status,
    key_type: KeyType,
    handle: String,
}

/// Returns the base64url encoding, with padding, of the SHA-256 hash of
/// `input`. The hash comes from `primitives`, as the C++ uses `crypto::hash`.
fn create_handle(primitives: &dyn Primitives, input: &[u8]) -> String {
    base64url_encode(&sha256_hash(primitives, input), true)
}

fn is_symmetric_key_type(key_type: KeyType) -> bool {
    matches!(key_type, KeyType::Raw128 | KeyType::Raw256)
}

fn is_asymmetric_key_type(key_type: KeyType) -> bool {
    matches!(key_type, KeyType::P256 | KeyType::Curve25519)
}

impl CryptAuthKey {
    /// The constructor for symmetric keys. A `None` handle is computed from
    /// the key as the SHA-256 hash of the key.
    pub fn new_symmetric(
        symmetric_key: impl Into<Vec<u8>>,
        status: Status,
        key_type: KeyType,
        handle: Option<String>,
        primitives: &dyn Primitives,
    ) -> Self {
        let symmetric_key = symmetric_key.into();
        let handle = handle.unwrap_or_else(|| create_handle(primitives, &symmetric_key));
        let key = Self {
            symmetric_key,
            public_key: Vec::new(),
            private_key: Vec::new(),
            status,
            key_type,
            handle,
        };
        debug_assert!(key.is_symmetric_key());
        debug_assert!(!key.symmetric_key.is_empty());
        debug_assert!(!key.handle.is_empty());
        key
    }

    /// The constructor for asymmetric keys. `public_key` is a serialized
    /// `securemessage::GenericPublicKey`. A `None` handle is computed from the
    /// public key.
    pub fn new_asymmetric(
        public_key: impl Into<Vec<u8>>,
        private_key: impl Into<Vec<u8>>,
        status: Status,
        key_type: KeyType,
        handle: Option<String>,
        primitives: &dyn Primitives,
    ) -> Self {
        let public_key = public_key.into();
        let handle = handle.unwrap_or_else(|| create_handle(primitives, &public_key));
        let key = Self {
            symmetric_key: Vec::new(),
            public_key,
            private_key: private_key.into(),
            status,
            key_type,
            handle,
        };
        debug_assert!(key.is_asymmetric_key());
        debug_assert!(!key.public_key.is_empty());
        debug_assert!(!key.handle.is_empty());
        key
    }

    /// `CryptAuthKey::FromDictionary`. Returns `None` when a required field is
    /// missing or has the wrong type. The status is any integer, and the key
    /// type must be one of the defined values.
    ///
    /// Unlike the constructors, this does not check that the key type is
    /// asymmetric for the asymmetric branch, as the C++ does only with a
    /// `DCHECK`: an unspecified type is read as an asymmetric key.
    pub fn from_dictionary(dict: &Dict) -> Option<Self> {
        let status = Status::from_i32(dict.get(STATUS_DICT_KEY)?.as_int()?);
        let key_type = KeyType::from_i32(dict.get(TYPE_DICT_KEY)?.as_int()?)?;
        let handle = dict.get(HANDLE_DICT_KEY)?.as_str()?;
        if handle.is_empty() {
            return None;
        }
        let handle = handle.to_string();

        if is_symmetric_key_type(key_type) {
            let symmetric_key = decode_from_value_string(dict.get(SYMMETRIC_KEY_DICT_KEY))?;
            if symmetric_key.is_empty() {
                return None;
            }
            return Some(Self {
                symmetric_key,
                public_key: Vec::new(),
                private_key: Vec::new(),
                status,
                key_type,
                handle,
            });
        }

        let public_key = decode_from_value_string(dict.get(PUBLIC_KEY_DICT_KEY));
        let private_key = decode_from_value_string(dict.get(PRIVATE_KEY_DICT_KEY));
        let (Some(public_key), Some(private_key)) = (public_key, private_key) else {
            return None;
        };
        if public_key.is_empty() {
            return None;
        }
        Some(Self {
            symmetric_key: Vec::new(),
            public_key,
            private_key,
            status,
            key_type,
            handle,
        })
    }

    /// True when the type is `RAW128` or `RAW256`.
    pub fn is_symmetric_key(&self) -> bool {
        is_symmetric_key_type(self.key_type)
    }

    /// True when the type is `P256` or `CURVE25519`.
    pub fn is_asymmetric_key(&self) -> bool {
        is_asymmetric_key_type(self.key_type)
    }

    /// The status of the key.
    pub fn status(&self) -> Status {
        self.status
    }

    /// The type of the key.
    pub fn key_type(&self) -> KeyType {
        self.key_type
    }

    /// The symmetric key. Only for symmetric keys; empty otherwise.
    pub fn symmetric_key(&self) -> &[u8] {
        debug_assert!(self.is_symmetric_key());
        &self.symmetric_key
    }

    /// The public key. Only for asymmetric keys; empty otherwise.
    pub fn public_key(&self) -> &[u8] {
        debug_assert!(self.is_asymmetric_key());
        &self.public_key
    }

    /// The private key. Only for asymmetric keys; empty otherwise.
    pub fn private_key(&self) -> &[u8] {
        debug_assert!(self.is_asymmetric_key());
        &self.private_key
    }

    /// The handle of the key: base64url text.
    pub fn handle(&self) -> &str {
        &self.handle
    }

    /// Sets the status of the key.
    pub fn set_status(&mut self, status: Status) {
        self.status = status;
    }

    /// `AsSymmetricKeyDictionary`: the handle, status, type and the encoded
    /// symmetric key.
    pub fn as_symmetric_key_dictionary(&self) -> Dict {
        debug_assert!(self.is_symmetric_key());
        let mut dict = self.common_dictionary();
        dict.insert(
            SYMMETRIC_KEY_DICT_KEY.to_string(),
            encode_as_value_string(&self.symmetric_key),
        );
        dict
    }

    /// `AsAsymmetricKeyDictionary`: the handle, status, type and the encoded
    /// public and private keys.
    pub fn as_asymmetric_key_dictionary(&self) -> Dict {
        debug_assert!(self.is_asymmetric_key());
        let mut dict = self.common_dictionary();
        dict.insert(
            PUBLIC_KEY_DICT_KEY.to_string(),
            encode_as_value_string(&self.public_key),
        );
        dict.insert(
            PRIVATE_KEY_DICT_KEY.to_string(),
            encode_as_value_string(&self.private_key),
        );
        dict
    }

    fn common_dictionary(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            HANDLE_DICT_KEY.to_string(),
            Value::String(self.handle.clone()),
        );
        dict.insert(
            STATUS_DICT_KEY.to_string(),
            Value::Int(self.status.as_i32()),
        );
        dict.insert(
            TYPE_DICT_KEY.to_string(),
            Value::Int(self.key_type.as_i32()),
        );
        dict
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    const FAKE_HANDLE: &str = "fake-handle";
    const FAKE_SYMMETRIC_KEY: &[u8] = b"fake-symmetric-key";
    const FAKE_SYMMETRIC_KEY_SHA256_HASH_BASE64URL: &str =
        "-lh4oqYTenQmzyIY8XJreGDJ95A4Sk41c15BQPKOmCY=";
    const FAKE_PUBLIC_KEY: &[u8] = b"fake-public-key";
    const FAKE_PUBLIC_KEY_SHA256_HASH_BASE64URL: &str =
        "vj5oRVhZmlDrE4G4RKNV37Etgr_XuNOwEFAzb888_KM=";
    const FAKE_PRIVATE_KEY: &[u8] = b"fake-private-key";

    fn primitives() -> ReferencePrimitives {
        ReferencePrimitives
    }

    fn symmetric(status: Status, key_type: KeyType) -> CryptAuthKey {
        CryptAuthKey::new_symmetric(FAKE_SYMMETRIC_KEY, status, key_type, None, &primitives())
    }

    fn asymmetric(status: Status, key_type: KeyType) -> CryptAuthKey {
        CryptAuthKey::new_asymmetric(
            FAKE_PUBLIC_KEY,
            FAKE_PRIVATE_KEY,
            status,
            key_type,
            None,
            &primitives(),
        )
    }

    fn dict_with(entries: &[(&str, Value)]) -> Dict {
        entries
            .iter()
            .map(|(key, value)| (key.to_string(), value.clone()))
            .collect()
    }

    #[test]
    fn create_symmetric_key() {
        let key = symmetric(Status::ACTIVE, KeyType::Raw256);
        assert!(key.is_symmetric_key());
        assert!(!key.is_asymmetric_key());
        assert_eq!(FAKE_SYMMETRIC_KEY, key.symmetric_key());
        assert_eq!(Status::ACTIVE, key.status());
        assert_eq!(KeyType::Raw256, key.key_type());
        assert_eq!(FAKE_SYMMETRIC_KEY_SHA256_HASH_BASE64URL, key.handle());

        let key_given_handle = CryptAuthKey::new_symmetric(
            FAKE_SYMMETRIC_KEY,
            Status::ACTIVE,
            KeyType::Raw256,
            Some(FAKE_HANDLE.to_string()),
            &primitives(),
        );
        assert_eq!(FAKE_HANDLE, key_given_handle.handle());
    }

    #[test]
    fn create_asymmetric_key() {
        let key = asymmetric(Status::ACTIVE, KeyType::P256);
        assert!(!key.is_symmetric_key());
        assert!(key.is_asymmetric_key());
        assert_eq!(FAKE_PUBLIC_KEY, key.public_key());
        assert_eq!(FAKE_PRIVATE_KEY, key.private_key());
        assert_eq!(Status::ACTIVE, key.status());
        assert_eq!(KeyType::P256, key.key_type());
        assert_eq!(FAKE_PUBLIC_KEY_SHA256_HASH_BASE64URL, key.handle());

        let key_given_handle = CryptAuthKey::new_asymmetric(
            FAKE_PUBLIC_KEY,
            FAKE_PRIVATE_KEY,
            Status::ACTIVE,
            KeyType::P256,
            Some(FAKE_HANDLE.to_string()),
            &primitives(),
        );
        assert_eq!(FAKE_HANDLE, key_given_handle.handle());
    }

    #[test]
    fn symmetric_key_as_dictionary() {
        let symmetric_key = CryptAuthKey::new_symmetric(
            FAKE_SYMMETRIC_KEY,
            Status::ACTIVE,
            KeyType::Raw256,
            Some(FAKE_HANDLE.to_string()),
            &primitives(),
        );
        let expected = dict_with(&[
            ("handle", Value::String(FAKE_HANDLE.to_string())),
            ("status", Value::Int(0)),
            ("type", Value::Int(2)),
            ("symmetric_key", encode_as_value_string(FAKE_SYMMETRIC_KEY)),
        ]);
        assert_eq!(expected, symmetric_key.as_symmetric_key_dictionary());
    }

    #[test]
    fn asymmetric_key_as_dictionary() {
        let asymmetric_key = CryptAuthKey::new_asymmetric(
            FAKE_PUBLIC_KEY,
            FAKE_PRIVATE_KEY,
            Status::ACTIVE,
            KeyType::P256,
            Some(FAKE_HANDLE.to_string()),
            &primitives(),
        );
        let expected = dict_with(&[
            ("handle", Value::String(FAKE_HANDLE.to_string())),
            ("status", Value::Int(0)),
            ("type", Value::Int(4)),
            ("public_key", encode_as_value_string(FAKE_PUBLIC_KEY)),
            ("private_key", encode_as_value_string(FAKE_PRIVATE_KEY)),
        ]);
        assert_eq!(expected, asymmetric_key.as_asymmetric_key_dictionary());
    }

    #[test]
    fn symmetric_key_from_dictionary() {
        let dict = dict_with(&[
            ("handle", Value::String(FAKE_HANDLE.to_string())),
            ("status", Value::Int(0)),
            ("type", Value::Int(2)),
            ("symmetric_key", encode_as_value_string(FAKE_SYMMETRIC_KEY)),
        ]);
        let key = CryptAuthKey::from_dictionary(&dict).expect("key");
        assert_eq!(
            CryptAuthKey::new_symmetric(
                FAKE_SYMMETRIC_KEY,
                Status::ACTIVE,
                KeyType::Raw256,
                Some(FAKE_HANDLE.to_string()),
                &primitives(),
            ),
            key
        );
    }

    #[test]
    fn asymmetric_key_from_dictionary() {
        let dict = dict_with(&[
            ("handle", Value::String(FAKE_HANDLE.to_string())),
            ("status", Value::Int(0)),
            ("type", Value::Int(4)),
            ("public_key", encode_as_value_string(FAKE_PUBLIC_KEY)),
            ("private_key", encode_as_value_string(FAKE_PRIVATE_KEY)),
        ]);
        let key = CryptAuthKey::from_dictionary(&dict).expect("key");
        assert_eq!(
            CryptAuthKey::new_asymmetric(
                FAKE_PUBLIC_KEY,
                FAKE_PRIVATE_KEY,
                Status::ACTIVE,
                KeyType::P256,
                Some(FAKE_HANDLE.to_string()),
                &primitives(),
            ),
            key
        );
    }

    #[test]
    fn key_from_dictionary_missing_handle() {
        let dict = dict_with(&[
            ("status", Value::Int(0)),
            ("type", Value::Int(2)),
            (
                "symmetric_key",
                Value::String("fake-symmetric-key".to_string()),
            ),
        ]);
        assert!(CryptAuthKey::from_dictionary(&dict).is_none());
    }

    #[test]
    fn key_from_dictionary_missing_status() {
        let dict = dict_with(&[
            ("handle", Value::String(FAKE_HANDLE.to_string())),
            ("type", Value::Int(2)),
            (
                "symmetric_key",
                Value::String("fake-symmetric-key".to_string()),
            ),
        ]);
        assert!(CryptAuthKey::from_dictionary(&dict).is_none());
    }

    #[test]
    fn key_from_dictionary_missing_type() {
        let dict = dict_with(&[
            ("handle", Value::String(FAKE_HANDLE.to_string())),
            ("status", Value::Int(0)),
            (
                "symmetric_key",
                Value::String("fake-symmetric-key".to_string()),
            ),
        ]);
        assert!(CryptAuthKey::from_dictionary(&dict).is_none());
    }

    #[test]
    fn symmetric_key_from_dictionary_missing_symmetric_key() {
        let dict = dict_with(&[
            ("handle", Value::String(FAKE_HANDLE.to_string())),
            ("status", Value::Int(0)),
            ("type", Value::Int(2)),
        ]);
        assert!(CryptAuthKey::from_dictionary(&dict).is_none());
    }

    #[test]
    fn asymmetric_key_from_dictionary_missing_public_key() {
        let dict = dict_with(&[
            ("handle", Value::String(FAKE_HANDLE.to_string())),
            ("status", Value::Int(0)),
            ("type", Value::Int(4)),
            ("private_key", encode_as_value_string(FAKE_PRIVATE_KEY)),
        ]);
        assert!(CryptAuthKey::from_dictionary(&dict).is_none());
    }

    #[test]
    fn asymmetric_key_from_dictionary_missing_private_key() {
        let dict = dict_with(&[
            ("handle", Value::String(FAKE_HANDLE.to_string())),
            ("status", Value::Int(0)),
            ("type", Value::Int(4)),
            ("public_key", encode_as_value_string(FAKE_PUBLIC_KEY)),
        ]);
        assert!(CryptAuthKey::from_dictionary(&dict).is_none());
    }

    #[test]
    fn equality() {
        let symmetric_key = symmetric(Status::ACTIVE, KeyType::Raw256);
        let asymmetric_key = asymmetric(Status::ACTIVE, KeyType::P256);
        assert_eq!(symmetric_key, symmetric(Status::ACTIVE, KeyType::Raw256));
        assert_eq!(asymmetric_key, asymmetric(Status::ACTIVE, KeyType::P256));
    }

    #[test]
    fn not_equality() {
        let symmetric_key = symmetric(Status::ACTIVE, KeyType::Raw256);
        let asymmetric_key = asymmetric(Status::ACTIVE, KeyType::P256);
        assert_ne!(symmetric_key, asymmetric_key);
        assert_ne!(symmetric_key, symmetric(Status::INACTIVE, KeyType::Raw256));
        assert_ne!(symmetric_key, symmetric(Status::ACTIVE, KeyType::Raw128));
        assert_ne!(
            symmetric_key,
            CryptAuthKey::new_symmetric(
                "different-sym-key",
                Status::ACTIVE,
                KeyType::Raw256,
                None,
                &primitives(),
            )
        );
        assert_ne!(asymmetric_key, asymmetric(Status::INACTIVE, KeyType::P256));
        assert_ne!(
            asymmetric_key,
            asymmetric(Status::ACTIVE, KeyType::Curve25519)
        );
        assert_ne!(
            asymmetric_key,
            CryptAuthKey::new_asymmetric(
                "different-pub-key",
                FAKE_PRIVATE_KEY,
                Status::ACTIVE,
                KeyType::P256,
                None,
                &primitives(),
            )
        );
        assert_ne!(
            asymmetric_key,
            CryptAuthKey::new_asymmetric(
                FAKE_PUBLIC_KEY,
                "different-priv-key",
                Status::ACTIVE,
                KeyType::P256,
                None,
                &primitives(),
            )
        );
    }

    #[test]
    fn key_type_values() {
        assert_eq!(Some(KeyType::Custom), KeyType::from_i32(127));
        assert_eq!(None, KeyType::from_i32(5));
        assert_eq!(None, KeyType::from_i32(-1));
    }
}
