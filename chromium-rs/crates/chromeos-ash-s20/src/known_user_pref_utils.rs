// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/login/auth/challenge_response/known_user_pref_utils`:
//! the known_user preference value of challenge-response keys.
//!
//! The format is a list of dictionaries, each with a base64 "public_key_spki"
//! and a base64 "extension_id".

use chromeos_ash_s3::challenge_response_key::{
    ChallengeResponseKey, DeserializedChallengeResponseKey,
};
use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::value::{Dict, List, Value};

const PUBLIC_KEY_SPKI_KEY: &str = "public_key_spki";
const EXTENSION_ID: &str = "extension_id";

/// `SerializeChallengeResponseKeysForKnownUser`.
pub fn serialize_challenge_response_keys_for_known_user(
    challenge_response_keys: &[ChallengeResponseKey],
) -> List {
    let mut pref_value = List::new();
    for key in challenge_response_keys {
        let spki_base64 = base64_encode(&key.public_key_spki_der);
        let mut key_representation = Dict::new();
        key_representation.insert(PUBLIC_KEY_SPKI_KEY.to_owned(), Value::String(spki_base64));
        key_representation.insert(
            EXTENSION_ID.to_owned(),
            Value::String(key.extension_id.clone()),
        );
        pref_value.push(Value::Dict(key_representation));
    }
    pref_value
}

/// `DeserializeSpkiKey`. A missing, invalid or empty value leaves `spki_key`
/// empty. The C++ logs a warning in each of these cases.
fn deserialize_spki_key(key_representation: &Dict, spki_key: &mut Vec<u8>) {
    let Some(spki_base64) = key_representation
        .get(PUBLIC_KEY_SPKI_KEY)
        .and_then(Value::as_str)
    else {
        return;
    };
    if let Some(decoded) = base64_decode(spki_base64) {
        *spki_key = decoded;
    }
}

/// `DeserializeExtensionId`. A missing value leaves `extension_id` empty.
fn deserialize_extension_id(key_representation: &Dict, extension_id: &mut String) {
    if let Some(value) = key_representation.get(EXTENSION_ID).and_then(Value::as_str) {
        *extension_id = value.to_owned();
    }
}

/// `DeserializeChallengeResponseKeyFromKnownUser`. Entries that are not
/// dictionaries, or that have no SPKI, are skipped. Returns whether any key
/// was read. `deserialized_challenge_response_keys` is cleared first.
pub fn deserialize_challenge_response_key_from_known_user(
    pref_value: &List,
    deserialized_challenge_response_keys: &mut Vec<DeserializedChallengeResponseKey>,
) -> bool {
    deserialized_challenge_response_keys.clear();
    for key_representation in pref_value {
        let Some(dict) = key_representation.as_dict() else {
            continue;
        };
        let mut deserialized = DeserializedChallengeResponseKey::default();
        deserialize_spki_key(dict, &mut deserialized.public_key_spki_der);
        deserialize_extension_id(dict, &mut deserialized.extension_id);
        if !deserialized.public_key_spki_der.is_empty() {
            deserialized_challenge_response_keys.push(deserialized);
        }
    }
    !deserialized_challenge_response_keys.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(spki: &[u8], extension: &str) -> ChallengeResponseKey {
        ChallengeResponseKey {
            public_key_spki_der: spki.to_vec(),
            extension_id: extension.to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn serialize_writes_base64_spki_and_extension_id() {
        let pref = serialize_challenge_response_keys_for_known_user(&[key(b"\x01\x02\x03", "ext")]);
        assert_eq!(
            Value::List(pref).to_json(),
            r#"[{"extension_id":"ext","public_key_spki":"AQID"}]"#
        );
    }

    #[test]
    fn round_trip_keeps_spki_and_extension_id() {
        let keys = [key(b"spki-bytes", "abc"), key(&[0, 255, 7], "")];
        let pref = serialize_challenge_response_keys_for_known_user(&keys);
        let mut out = Vec::new();
        assert!(deserialize_challenge_response_key_from_known_user(
            &pref, &mut out
        ));
        assert_eq!(2, out.len());
        assert_eq!(b"spki-bytes".to_vec(), out[0].public_key_spki_der);
        assert_eq!("abc", out[0].extension_id);
        assert_eq!(vec![0u8, 255, 7], out[1].public_key_spki_der);
        assert_eq!("", out[1].extension_id);
    }

    #[test]
    fn deserialize_skips_bad_entries_and_clears_output() {
        let pref: List = vec![
            Value::Int(1),
            Value::Dict(Dict::new()),
            Value::Dict(
                [(
                    PUBLIC_KEY_SPKI_KEY.to_owned(),
                    Value::String("not base64!".to_owned()),
                )]
                .into_iter()
                .collect(),
            ),
            Value::Dict(
                [(PUBLIC_KEY_SPKI_KEY.to_owned(), Value::String(String::new()))]
                    .into_iter()
                    .collect(),
            ),
        ];
        let mut out = vec![DeserializedChallengeResponseKey::default()];
        assert!(!deserialize_challenge_response_key_from_known_user(
            &pref, &mut out
        ));
        assert!(out.is_empty());
    }
}
