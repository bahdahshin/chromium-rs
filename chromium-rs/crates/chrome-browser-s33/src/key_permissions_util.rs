// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/platform_keys/key_permissions/key_permissions_util.{h,cc}`.
//!
//! The entries are kept in the profile preference `platform_keys`, keyed by the
//! Base64 of the key's SubjectPublicKeyInfo DER. The preference service is taken
//! as [`PlatformKeysPrefs`]. The `chaps::KeyPermissions` message is not in the
//! source tree, so it is taken as [`KeyPermissionsProto`].

use chromium_base::strings::base64_encode;
use chromium_base::value::{Dict, Value};

/// `ash::prefs::kPlatformKeys`.
pub const PREF_PLATFORM_KEYS: &str = "platform_keys";
/// The key under which the usage of a key is stored.
pub const PREF_KEY_USAGE: &str = "keyUsage";
/// The value of `keyUsage` for a corporate key.
pub const PREF_KEY_USAGE_CORPORATE: &str = "corporate";

/// The profile preferences that this file reads and writes.
pub trait PlatformKeysPrefs {
    /// `GetDict(path)`.
    fn get_dict(&self, path: &str) -> Dict;
    /// `SetDict(path, dict)`, which a `ScopedDictPrefUpdate` ends with.
    fn set_dict(&self, path: &str, dict: Dict);
}

/// The `chaps::KeyPermissions` message.
pub trait KeyPermissionsProto: Sized {
    /// `SerializeToArray` into a buffer of `ByteSizeLong()` bytes.
    fn serialize(&self) -> Vec<u8>;
    /// `ParseFromArray`. Returns false if the bytes are not a valid message.
    fn parse_from_array(&mut self, bytes: &[u8]) -> bool;
}

/// `GetPrefsEntry`: the entry of the key, or `None` when there is no profile.
fn get_prefs_entry(
    public_key_spki_der_b64: &str,
    profile_prefs: Option<&dyn PlatformKeysPrefs>,
) -> Option<Value> {
    let profile_prefs = profile_prefs?;
    let platform_keys = profile_prefs.get_dict(PREF_PLATFORM_KEYS);
    platform_keys.get(public_key_spki_der_b64).cloned()
}

/// Whether the key is marked as corporate in the preferences.
pub fn is_user_key_marked_corporate_in_pref(
    public_key_spki_der: &[u8],
    profile_prefs: Option<&dyn PlatformKeysPrefs>,
) -> bool {
    let Some(prefs_entry) = get_prefs_entry(&base64_encode(public_key_spki_der), profile_prefs)
    else {
        return false;
    };
    // An entry that is not a dictionary is never marked as corporate.
    match prefs_entry.as_dict() {
        Some(entry) => {
            entry.get(PREF_KEY_USAGE).and_then(Value::as_str) == Some(PREF_KEY_USAGE_CORPORATE)
        }
        None => false,
    }
}

/// Marks the key as corporate in the preferences. Does nothing without a
/// profile.
pub fn mark_user_key_corporate_in_pref(
    public_key_spki_der: &[u8],
    profile_prefs: Option<&dyn PlatformKeysPrefs>,
) {
    let Some(profile_prefs) = profile_prefs else {
        return;
    };
    let mut platform_keys = profile_prefs.get_dict(PREF_PLATFORM_KEYS);
    let mut new_pref_entry = Dict::new();
    new_pref_entry.insert(
        PREF_KEY_USAGE.to_owned(),
        Value::from(PREF_KEY_USAGE_CORPORATE),
    );
    platform_keys.insert(
        base64_encode(public_key_spki_der),
        Value::Dict(new_pref_entry),
    );
    profile_prefs.set_dict(PREF_PLATFORM_KEYS, platform_keys);
}

/// Serializes the permissions message.
pub fn key_permissions_proto_to_bytes<M: KeyPermissionsProto>(message: &M) -> Vec<u8> {
    message.serialize()
}

/// Parses the permissions message. Returns false if the bytes do not parse.
#[must_use]
pub fn key_permissions_proto_from_bytes<M: KeyPermissionsProto>(
    bytes: &[u8],
    message: &mut M,
) -> bool {
    message.parse_from_array(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakePrefs {
        dict: RefCell<Dict>,
        writes: RefCell<usize>,
    }

    impl PlatformKeysPrefs for FakePrefs {
        fn get_dict(&self, path: &str) -> Dict {
            assert_eq!(PREF_PLATFORM_KEYS, path);
            self.dict.borrow().clone()
        }
        fn set_dict(&self, path: &str, dict: Dict) {
            assert_eq!(PREF_PLATFORM_KEYS, path);
            *self.writes.borrow_mut() += 1;
            *self.dict.borrow_mut() = dict;
        }
    }

    #[test]
    fn no_profile_means_not_corporate() {
        assert!(!is_user_key_marked_corporate_in_pref(b"key", None));
    }

    #[test]
    fn mark_then_read() {
        let prefs = FakePrefs::default();
        let key = b"\x30\x82\x01";
        assert!(!is_user_key_marked_corporate_in_pref(key, Some(&prefs)));
        mark_user_key_corporate_in_pref(key, Some(&prefs));
        assert_eq!(1, *prefs.writes.borrow());
        assert!(is_user_key_marked_corporate_in_pref(key, Some(&prefs)));
        // The entry is stored under the Base64 of the key.
        let dict = prefs.dict.borrow();
        let entry = dict
            .get(&base64_encode(key))
            .and_then(Value::as_dict)
            .unwrap();
        assert_eq!(
            Some(PREF_KEY_USAGE_CORPORATE),
            entry.get(PREF_KEY_USAGE).and_then(Value::as_str)
        );
    }

    #[test]
    fn other_usage_is_not_corporate() {
        let prefs = FakePrefs::default();
        let mut entry = Dict::new();
        entry.insert(PREF_KEY_USAGE.to_owned(), Value::from("user"));
        let mut dict = Dict::new();
        dict.insert(base64_encode(b"k"), Value::Dict(entry));
        *prefs.dict.borrow_mut() = dict;
        assert!(!is_user_key_marked_corporate_in_pref(b"k", Some(&prefs)));
    }

    #[test]
    fn mark_without_profile_writes_nothing() {
        mark_user_key_corporate_in_pref(b"k", None);
    }

    #[derive(Default, Debug, PartialEq)]
    struct FakeMessage(Vec<u8>);

    impl KeyPermissionsProto for FakeMessage {
        fn serialize(&self) -> Vec<u8> {
            self.0.clone()
        }
        fn parse_from_array(&mut self, bytes: &[u8]) -> bool {
            if bytes.first() == Some(&0xff) {
                return false;
            }
            self.0 = bytes.to_vec();
            true
        }
    }

    #[test]
    fn proto_round_trip() {
        let message = FakeMessage(vec![1, 2, 3]);
        let bytes = key_permissions_proto_to_bytes(&message);
        let mut parsed = FakeMessage::default();
        assert!(key_permissions_proto_from_bytes(&bytes, &mut parsed));
        assert_eq!(message, parsed);
    }

    #[test]
    fn proto_parse_failure() {
        let mut parsed = FakeMessage::default();
        assert!(!key_permissions_proto_from_bytes(&[0xff, 1], &mut parsed));
    }
}
