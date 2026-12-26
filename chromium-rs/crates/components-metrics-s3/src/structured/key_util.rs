// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/structured/lib/key_util.{h,cc}`: creates and converts
//! the keys that hash strings for structured metrics.

use chromium_base::token::{Random, UnguessableToken};
use chromium_base::value::{Dict, Value};
use chromium_proto::components::metrics::structured::lib::proto::key::KeyProto;

/// Key size to hash strings for structured metrics.
pub const KEY_SIZE: usize = 32;

const KEY_STRING: &str = "key";
const LAST_ROTATION_STRING: &str = "last_rotation";
const ROTATION_PERIOD_STRING: &str = "rotation_period";

/// Generates a new key to be used for hashing. This creates new keys, and
/// replaces a key that needs to be rotated.
///
/// The key is the text of an `UnguessableToken`, so it takes its randomness
/// from `random`.
///
/// # Panics
///
/// Panics if the token text is not [`KEY_SIZE`] bytes. This is the C++ `CHECK`,
/// which cannot fail, because the text of a token has a fixed size.
pub fn generate_new_key(random: &dyn Random) -> String {
    let key = UnguessableToken::create(random).to_string();
    assert_eq!(key.len(), KEY_SIZE);
    key
}

/// Helper conversion from a [`KeyProto`] to a dictionary value. The rotation
/// times are stored as `int`, as the C++ does. Their values should never exceed
/// `int`, and the conversion truncates them when they do.
pub fn create_value_from_key_proto(proto: &KeyProto) -> Value {
    let mut key = Dict::new();
    key.insert(
        KEY_STRING.to_string(),
        Value::String(proto.key().to_string()),
    );
    key.insert(
        LAST_ROTATION_STRING.to_string(),
        Value::Int(proto.last_rotation() as i32),
    );
    key.insert(
        ROTATION_PERIOD_STRING.to_string(),
        Value::Int(proto.rotation_period() as i32),
    );
    Value::Dict(key)
}

/// Helper conversion from a dictionary value to a [`KeyProto`]. Returns `None`
/// unless the dictionary has a string `key` and integer `last_rotation` and
/// `rotation_period`, as the C++ `Find*` functions require.
pub fn create_key_proto_from_value(value: &Dict) -> Option<KeyProto> {
    let Some(Value::String(key)) = value.get(KEY_STRING) else {
        return None;
    };
    let Some(Value::Int(last_rotation)) = value.get(LAST_ROTATION_STRING) else {
        return None;
    };
    let Some(Value::Int(rotation_period)) = value.get(ROTATION_PERIOD_STRING) else {
        return None;
    };
    Some(KeyProto {
        key: Some(key.clone()),
        last_rotation: Some(i64::from(*last_rotation)),
        rotation_period: Some(i64::from(*rotation_period)),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;

    #[test]
    fn generate_new_key_is_token_text() {
        let random = TestRandom::default();
        let key = generate_new_key(&random);
        assert_eq!(key.len(), KEY_SIZE);
        assert!(key.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn key_proto_round_trips_through_value() {
        let proto = KeyProto {
            key: Some("abc".to_string()),
            last_rotation: Some(12),
            rotation_period: Some(7),
            ..Default::default()
        };
        let value = create_value_from_key_proto(&proto);
        let Value::Dict(dict) = value else {
            panic!("a dictionary is expected");
        };
        assert_eq!(create_key_proto_from_value(&dict), Some(proto));
    }

    #[test]
    fn missing_or_wrong_fields_give_none() {
        let mut dict = Dict::new();
        dict.insert(KEY_STRING.to_string(), Value::String("abc".to_string()));
        dict.insert(LAST_ROTATION_STRING.to_string(), Value::Int(1));
        assert_eq!(create_key_proto_from_value(&dict), None);

        // A double is not an int, as FindInt requires.
        dict.insert(ROTATION_PERIOD_STRING.to_string(), Value::Double(2.0));
        assert_eq!(create_key_proto_from_value(&dict), None);

        dict.insert(ROTATION_PERIOD_STRING.to_string(), Value::Int(2));
        dict.insert(KEY_STRING.to_string(), Value::Int(5));
        assert_eq!(create_key_proto_from_value(&dict), None);
    }
}
