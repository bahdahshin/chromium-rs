// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/public/public_key_credential_user_entity.h` and `.cc`: the user
//! entity of a make credential request, with its ID, name and display name.

use components_cbor_s1::values::{MapValue, Value};
use device_fido_s1::fido_constants::{
    DISPLAY_NAME_MAP_KEY, ENTITY_ID_MAP_KEY, ENTITY_NAME_MAP_KEY,
};

/// Optional parameters used when the entity is serialized to CBOR.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SerializationOpts {
    /// If true, an empty display name is included in the CBOR map. Empty display
    /// names result in `CTAP1_ERR_INVALID_LENGTH` on some security keys, but
    /// iPhones refuse to make a passkey if they do not receive the display name.
    pub include_empty_display_name: bool,
}

/// A user ID, an optional user name and an optional display name, as in the
/// CTAP spec.
#[derive(Clone, Debug, Default)]
pub struct PublicKeyCredentialUserEntity {
    pub id: Vec<u8>,
    pub name: Option<String>,
    pub display_name: Option<String>,
    /// Options that govern the serialization of the request to CBOR.
    pub serialization_options: SerializationOpts,
}

impl PartialEq for PublicKeyCredentialUserEntity {
    /// `PublicKeyCredentialUserEntity::operator==`. Compares the ID, the name and
    /// the display name, not the serialization options.
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.name == other.name && self.display_name == other.display_name
    }
}

impl Eq for PublicKeyCredentialUserEntity {}

impl PublicKeyCredentialUserEntity {
    /// `PublicKeyCredentialUserEntity::PublicKeyCredentialUserEntity` with only
    /// the ID.
    pub fn new(id: Vec<u8>) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }

    /// `PublicKeyCredentialUserEntity::PublicKeyCredentialUserEntity` with the
    /// name and display name.
    pub fn with_names(id: Vec<u8>, name: Option<String>, display_name: Option<String>) -> Self {
        Self {
            id,
            name,
            display_name,
            serialization_options: SerializationOpts::default(),
        }
    }

    /// `PublicKeyCredentialUserEntity::CreateFromCBORValue`. Parses a user
    /// entity map. The C++ code treats `name` and `displayName` as optional,
    /// though WebAuthn requires them.
    pub fn create_from_cbor_value(cbor: &Value) -> Option<Self> {
        let Value::Map(map) = cbor else {
            return None;
        };
        let id = match map.get(&Value::from(ENTITY_ID_MAP_KEY))? {
            Value::ByteString(id) => id.clone(),
            _ => return None,
        };
        let mut user = Self::new(id);
        if let Some(name) = map.get(&Value::from(ENTITY_NAME_MAP_KEY)) {
            match name {
                Value::String(name) => user.name = Some(name.clone()),
                _ => return None,
            }
        }
        if let Some(display_name) = map.get(&Value::from(DISPLAY_NAME_MAP_KEY)) {
            match display_name {
                Value::String(display_name) => user.display_name = Some(display_name.clone()),
                _ => return None,
            }
        }
        Some(user)
    }
}

/// `AsCBOR(const PublicKeyCredentialUserEntity&)`: a map with the ID, and the
/// name and display name when they are set. An empty display name is left out
/// unless `include_empty_display_name` is set.
pub fn as_cbor(user: &PublicKeyCredentialUserEntity) -> Value {
    let mut user_map = MapValue::new();
    user_map.insert(Value::from(ENTITY_ID_MAP_KEY), Value::from(user.id.clone()));
    if let Some(name) = &user.name {
        user_map.insert(Value::from(ENTITY_NAME_MAP_KEY), Value::from(name.as_str()));
    }
    if let Some(display_name) = &user.display_name {
        if !display_name.is_empty() || user.serialization_options.include_empty_display_name {
            user_map.insert(
                Value::from(DISPLAY_NAME_MAP_KEY),
                Value::from(display_name.as_str()),
            );
        }
    }
    Value::from(user_map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_reads_optional_names() {
        let mut map = MapValue::new();
        map.insert(Value::from("id"), Value::from(vec![1u8]));
        map.insert(Value::from("name"), Value::from("alice"));
        let user = PublicKeyCredentialUserEntity::create_from_cbor_value(&Value::from(map))
            .expect("a valid entity");
        assert_eq!(user.name.as_deref(), Some("alice"));
        assert_eq!(user.display_name, None);
    }

    #[test]
    fn create_rejects_a_non_string_name() {
        let mut map = MapValue::new();
        map.insert(Value::from("id"), Value::from(vec![1u8]));
        map.insert(Value::from("name"), Value::Integer(3));
        assert!(PublicKeyCredentialUserEntity::create_from_cbor_value(&Value::from(map)).is_none());
    }

    #[test]
    fn empty_display_name_is_left_out_by_default() {
        let mut user =
            PublicKeyCredentialUserEntity::with_names(vec![2], None, Some(String::new()));
        let mut expected = MapValue::new();
        expected.insert(Value::from("id"), Value::from(vec![2u8]));
        assert_eq!(as_cbor(&user), Value::from(expected.clone()));
        user.serialization_options.include_empty_display_name = true;
        expected.insert(Value::from("displayName"), Value::from(""));
        assert_eq!(as_cbor(&user), Value::from(expected));
    }
}
