// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/sync_trusted_vault_keys.h`
//! and `.cc`: the sync trusted vault keys that the sign-in page sends.
//!
//! `base::Value` has no binary type in `chromium-base`, so the JavaScript input is
//! [`JsValue`], which adds [`JsValue::Blob`] for the `base::Value` binary values.

use std::collections::BTreeMap;

use google_apis_gaia_s1::gaia_id::GaiaId;

const ENCRYPTION_KEYS_DICT_KEY: &str = "encryptionKeys";
const GAIA_ID_DICT_KEY: &str = "obfuscatedGaiaId";
const KEY_MATERIAL_DICT_KEY: &str = "keyMaterial";
const METHOD_TYPE_HINT_DICT_KEY: &str = "type";
const PUBLIC_KEY_DICT_KEY: &str = "publicKey";
const TRUSTED_RECOVERY_METHODS_DICT_KEY: &str = "trustedRecoveryMethods";
const VERSION_DICT_KEY: &str = "version";

/// A value received from JavaScript: the `base::Value` types, and the binary data
/// that `base::Value` holds as a blob.
#[derive(Clone, Debug, PartialEq)]
pub enum JsValue {
    Null,
    Bool(bool),
    Int(i32),
    Double(f64),
    String(String),
    Blob(Vec<u8>),
    List(Vec<JsValue>),
    Dict(JsDict),
}

/// A `base::DictValue` with binary values.
pub type JsDict = BTreeMap<String, JsValue>;

/// `DictValue::FindBlob`: the blob at `key`, if the value is one.
fn find_blob<'a>(dict: &'a JsDict, key: &str) -> Option<&'a [u8]> {
    match dict.get(key) {
        Some(JsValue::Blob(bytes)) => Some(bytes),
        _ => None,
    }
}

/// `DictValue::FindInt`: only an integer value counts, as in C++.
fn find_int(dict: &JsDict, key: &str) -> Option<i32> {
    match dict.get(key) {
        Some(JsValue::Int(n)) => Some(*n),
        _ => None,
    }
}

/// `DictValue::FindString`.
fn find_string<'a>(dict: &'a JsDict, key: &str) -> Option<&'a str> {
    match dict.get(key) {
        Some(JsValue::String(text)) => Some(text),
        _ => None,
    }
}

/// `DictValue::FindList`.
fn find_list<'a>(dict: &'a JsDict, key: &str) -> Option<&'a [JsValue]> {
    match dict.get(key) {
        Some(JsValue::List(list)) => Some(list),
        _ => None,
    }
}

/// `KeyMaterialAndVersion`.
#[derive(Clone, Debug, PartialEq)]
struct KeyMaterialAndVersion {
    key_material: Vec<u8>,
    version: i32,
}

fn parse_single_encryption_key(js_object: &JsDict) -> Option<KeyMaterialAndVersion> {
    let key_material = find_blob(js_object, KEY_MATERIAL_DICT_KEY)?.to_vec();
    Some(KeyMaterialAndVersion {
        key_material,
        version: find_int(js_object, VERSION_DICT_KEY).unwrap_or(0),
    })
}

fn parse_single_trusted_recovery_method(js_object: &JsDict) -> Option<TrustedRecoveryMethod> {
    let public_key = find_blob(js_object, PUBLIC_KEY_DICT_KEY)?.to_vec();
    Some(TrustedRecoveryMethod {
        public_key,
        type_hint: find_int(js_object, METHOD_TYPE_HINT_DICT_KEY).unwrap_or(0),
    })
}

/// `ParseList`: parses each dictionary of `list` that `entry_parser` accepts. A
/// missing list gives nothing. C++ calls `GetDict()` on each entry, which needs a
/// dictionary. Here an entry that is not a dictionary is skipped and the others
/// are still parsed.
fn parse_list<T>(list: Option<&[JsValue]>, entry_parser: impl Fn(&JsDict) -> Option<T>) -> Vec<T> {
    let Some(list) = list else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|entry| match entry {
            JsValue::Dict(dict) => entry_parser(dict),
            _ => None,
        })
        .collect()
}

/// `SyncTrustedVaultKeys::TrustedRecoveryMethod`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedRecoveryMethod {
    pub public_key: Vec<u8>,
    pub type_hint: i32,
}

/// `ash::SyncTrustedVaultKeys`: keys about the user's encryption keys, received
/// during the sign-in flow.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncTrustedVaultKeys {
    gaia_id: GaiaId,
    encryption_keys: Vec<Vec<u8>>,
    last_encryption_key_version: i32,
    trusted_recovery_methods: Vec<TrustedRecoveryMethod>,
}

impl Default for SyncTrustedVaultKeys {
    fn default() -> Self {
        Self {
            gaia_id: GaiaId::new(String::new()),
            encryption_keys: Vec::new(),
            last_encryption_key_version: 0,
            trusted_recovery_methods: Vec::new(),
        }
    }
}

impl SyncTrustedVaultKeys {
    /// `FromJs`: reads an object of type SyncTrustedVaultKeys from authenticator.js.
    /// Keys with version 0 are skipped, as in C++. `last_encryption_key_version`
    /// is the version of the last key that is kept.
    pub fn from_js(js_object: &JsDict) -> Self {
        let mut result = Self::default();
        if let Some(gaia_id) = find_string(js_object, GAIA_ID_DICT_KEY) {
            result.gaia_id = GaiaId::new(gaia_id.to_owned());
        }
        let encryption_keys = parse_list(
            find_list(js_object, ENCRYPTION_KEYS_DICT_KEY),
            parse_single_encryption_key,
        );
        for key in encryption_keys {
            if key.version != 0 {
                result.encryption_keys.push(key.key_material);
                result.last_encryption_key_version = key.version;
            }
        }
        result.trusted_recovery_methods = parse_list(
            find_list(js_object, TRUSTED_RECOVERY_METHODS_DICT_KEY),
            parse_single_trusted_recovery_method,
        );
        result
    }

    pub fn gaia_id(&self) -> &GaiaId {
        &self.gaia_id
    }

    pub fn encryption_keys(&self) -> &[Vec<u8>] {
        &self.encryption_keys
    }

    pub fn last_encryption_key_version(&self) -> i32 {
        self.last_encryption_key_version
    }

    pub fn trusted_recovery_methods(&self) -> &[TrustedRecoveryMethod] {
        &self.trusted_recovery_methods
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_value(key_material: &[u8], version: Option<i32>) -> JsValue {
        let mut dict = JsDict::new();
        dict.insert(
            KEY_MATERIAL_DICT_KEY.to_owned(),
            JsValue::Blob(key_material.to_vec()),
        );
        if let Some(version) = version {
            dict.insert(VERSION_DICT_KEY.to_owned(), JsValue::Int(version));
        }
        JsValue::Dict(dict)
    }

    fn public_key_and_type(public_key: &[u8], type_hint: i32) -> JsValue {
        let mut dict = JsDict::new();
        dict.insert(
            PUBLIC_KEY_DICT_KEY.to_owned(),
            JsValue::Blob(public_key.to_vec()),
        );
        dict.insert(
            METHOD_TYPE_HINT_DICT_KEY.to_owned(),
            JsValue::Int(type_hint),
        );
        JsValue::Dict(dict)
    }

    fn root_with(key: &str, list: Vec<JsValue>) -> JsDict {
        let mut root = JsDict::new();
        root.insert(key.to_owned(), JsValue::List(list));
        root
    }

    #[test]
    fn default_constructor() {
        let keys = SyncTrustedVaultKeys::default();
        assert!(keys.encryption_keys().is_empty());
        assert_eq!(0, keys.last_encryption_key_version());
        assert!(keys.trusted_recovery_methods().is_empty());
    }

    #[test]
    fn from_js_with_empty_dictionary() {
        let keys = SyncTrustedVaultKeys::from_js(&JsDict::new());
        assert_eq!(SyncTrustedVaultKeys::default(), keys);
    }

    #[test]
    fn from_js_with_invalid_dictionary() {
        let mut value = JsDict::new();
        value.insert("foo".to_owned(), JsValue::String("bar".to_owned()));
        let keys = SyncTrustedVaultKeys::from_js(&value);
        assert_eq!(SyncTrustedVaultKeys::default(), keys);
    }

    #[test]
    fn from_js_with_gaia_id() {
        let mut value = JsDict::new();
        value.insert(
            GAIA_ID_DICT_KEY.to_owned(),
            JsValue::String("user1".to_owned()),
        );
        let keys = SyncTrustedVaultKeys::from_js(&value);
        assert_eq!("user1", keys.gaia_id().as_str());
    }

    #[test]
    fn from_js_with_encryption_keys() {
        let material1 = [1, 2, 3, 4];
        let material2 = [5, 6, 7, 8];
        let version1 = 17;
        let version2 = 15;
        let root = root_with(
            ENCRYPTION_KEYS_DICT_KEY,
            vec![
                key_value(&material1, Some(version1)),
                key_value(&material2, Some(version2)),
            ],
        );
        let keys = SyncTrustedVaultKeys::from_js(&root);
        assert_eq!(version2, keys.last_encryption_key_version());
        assert_eq!(
            [material1.to_vec(), material2.to_vec()].as_slice(),
            keys.encryption_keys()
        );
        assert!(keys.trusted_recovery_methods().is_empty());
    }

    #[test]
    fn from_js_with_encryption_keys_with_missing_version() {
        let material1 = [1, 2, 3, 4];
        let material2 = [5, 6, 7, 8];
        let version1 = 17;
        let root = root_with(
            ENCRYPTION_KEYS_DICT_KEY,
            vec![
                key_value(&material1, Some(version1)),
                key_value(&material2, None),
            ],
        );
        let keys = SyncTrustedVaultKeys::from_js(&root);
        assert_eq!(version1, keys.last_encryption_key_version());
        assert_eq!([material1.to_vec()].as_slice(), keys.encryption_keys());
        assert!(keys.trusted_recovery_methods().is_empty());
    }

    #[test]
    fn from_js_with_trusted_recovery_methods() {
        let public_key1 = [1, 2, 3, 4];
        let public_key2 = [5, 6, 7, 8];
        let method_type1 = 7;
        let method_type2 = 8;
        let root = root_with(
            TRUSTED_RECOVERY_METHODS_DICT_KEY,
            vec![
                public_key_and_type(&public_key1, method_type1),
                public_key_and_type(&public_key2, method_type2),
            ],
        );
        let keys = SyncTrustedVaultKeys::from_js(&root);
        assert_eq!(0, keys.last_encryption_key_version());
        assert!(keys.encryption_keys().is_empty());
        assert_eq!(
            [
                TrustedRecoveryMethod {
                    public_key: public_key1.to_vec(),
                    type_hint: method_type1,
                },
                TrustedRecoveryMethod {
                    public_key: public_key2.to_vec(),
                    type_hint: method_type2,
                },
            ]
            .as_slice(),
            keys.trusted_recovery_methods()
        );
    }
}
