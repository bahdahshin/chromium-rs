// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/dictionary_hash_store_contents.h` and
//! `.cc`. The contents are kept under the `protection` key of a dictionary.

use std::collections::BTreeMap;

use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};

use crate::hash_store_contents::HashStoreContents;

const PREF_AUTHENTICATORS_PATH: &str = "protection.macs";
const SUPER_HMAC_PREF: &str = "protection.super_mac";
const SUPER_ENCRYPTED_HASH_PREF: &str = "protection.super_encrypted_hash";

/// `FindDictByDottedPath`: the dictionary at `path`, if the value there is one.
fn find_dict<'a>(dict: &'a Dict, path: &str) -> Option<&'a Dict> {
    find_by_dotted_path(dict, path)?.as_dict()
}

/// `FindStringByDottedPath`: the string at `path`, if the value there is one.
fn find_string(dict: &Dict, path: &str) -> Option<String> {
    find_by_dotted_path(dict, path)?.as_str().map(str::to_owned)
}

/// `DictionaryHashStoreContents`. It reads from and writes to `storage`.
pub struct DictionaryHashStoreContents<'a> {
    storage: &'a mut Dict,
}

impl<'a> DictionaryHashStoreContents<'a> {
    /// Constructs a `DictionaryHashStoreContents` that reads from and writes to
    /// `storage`.
    pub fn new(storage: &'a mut Dict) -> Self {
        Self { storage }
    }

    /// `CopyContents`: copies all values used by this store (under
    /// `protection`) from `source` into `dest`.
    pub fn copy_contents(source: &Dict, dest: &mut Dict) {
        for path in [
            PREF_AUTHENTICATORS_PATH,
            SUPER_HMAC_PREF,
            SUPER_ENCRYPTED_HASH_PREF,
        ] {
            if let Some(value) = find_by_dotted_path(source, path) {
                set_by_dotted_path(dest, path, value.clone());
            }
        }
    }

    /// `GetMutableContents`: the authenticators, created if `create_if_null`
    /// is true and they are missing.
    fn get_mutable_contents(&mut self, create_if_null: bool) -> Option<&mut Dict> {
        if create_if_null && find_dict(self.storage, PREF_AUTHENTICATORS_PATH).is_none() {
            set_by_dotted_path(
                self.storage,
                PREF_AUTHENTICATORS_PATH,
                Value::Dict(Dict::new()),
            );
        }
        find_by_dotted_path_mut(self.storage, PREF_AUTHENTICATORS_PATH)?.as_dict_mut()
    }
}

impl HashStoreContents for DictionaryHashStoreContents<'_> {
    fn is_copyable(&self) -> bool {
        false
    }

    /// # Panics
    /// Always panics: this store does not support copies, as in C++ where
    /// `MakeCopy` is `NOTREACHED`.
    fn make_copy(&self) -> Box<dyn HashStoreContents> {
        unreachable!("DictionaryHashStoreContents does not support MakeCopy")
    }

    fn get_uma_suffix(&self) -> &'static str {
        // To stay consistent with existing reported data, do not append a suffix
        // when reporting UMA stats for this content.
        ""
    }

    fn reset(&mut self) {
        remove_by_dotted_path(self.storage, PREF_AUTHENTICATORS_PATH);
    }

    fn get_atomic_pref_authenticator(&self, path: &str) -> Option<String> {
        let authenticators = self.get_contents()?;
        find_string(authenticators, path)
    }

    fn get_split_pref_authenticators(&self, path: &str) -> Option<BTreeMap<String, String>> {
        let authenticators = self.get_contents()?;
        let split = find_dict(authenticators, path)?;
        // The C++ reaches `NOTREACHED()` for a value that is not a string.
        // Here the whole read fails instead, so no partial map is returned.
        let mut out = BTreeMap::new();
        for (key, value) in split {
            out.insert(key.clone(), value.as_str()?.to_owned());
        }
        Some(out)
    }

    fn set_atomic_pref_authenticator(&mut self, path: &str, value: &str) {
        let Some(authenticators) = self.get_mutable_contents(true) else {
            return;
        };
        set_by_dotted_path(authenticators, path, Value::String(value.to_owned()));
    }

    fn set_split_pref_authenticator(&mut self, path: &str, split_path: &str, value: &str) {
        let Some(authenticators) = self.get_mutable_contents(true) else {
            return;
        };
        if find_dict(authenticators, path).is_none() {
            set_by_dotted_path(authenticators, path, Value::Dict(Dict::new()));
        }
        let Some(split_dict) =
            find_by_dotted_path_mut(authenticators, path).and_then(Value::as_dict_mut)
        else {
            return;
        };
        split_dict.insert(split_path.to_owned(), Value::String(value.to_owned()));
    }

    fn import_authenticator(&mut self, path: &str, in_value: &Value) {
        let Some(authenticators) = self.get_mutable_contents(true) else {
            return;
        };
        set_by_dotted_path(authenticators, path, in_value.clone());
    }

    fn remove_authenticator(&mut self, path: &str) -> bool {
        match self.get_mutable_contents(false) {
            Some(authenticators) => remove_by_dotted_path(authenticators, path),
            None => false,
        }
    }

    fn supports_super_authenticator(&self) -> bool {
        true
    }

    fn get_contents(&self) -> Option<&Dict> {
        find_dict(self.storage, PREF_AUTHENTICATORS_PATH)
    }

    fn get_super_hmac(&self) -> String {
        find_string(self.storage, SUPER_HMAC_PREF).unwrap_or_default()
    }

    fn set_super_hmac(&mut self, super_hmac: &str) {
        set_by_dotted_path(
            self.storage,
            SUPER_HMAC_PREF,
            Value::String(super_hmac.to_owned()),
        );
    }

    fn get_super_encrypted_hash(&self) -> String {
        find_string(self.storage, SUPER_ENCRYPTED_HASH_PREF).unwrap_or_default()
    }

    fn set_super_encrypted_hash(&mut self, super_encrypted_hash: &str) {
        set_by_dotted_path(
            self.storage,
            SUPER_ENCRYPTED_HASH_PREF,
            Value::String(super_encrypted_hash.to_owned()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_contents() {
        let mut source = Dict::new();
        {
            let mut contents = DictionaryHashStoreContents::new(&mut source);
            contents.set_atomic_pref_authenticator("atomic.pref", "atomic_mac");
            contents.set_split_pref_authenticator("split.pref", "key", "split_mac");
            contents.set_super_hmac("super_mac");
            contents.set_super_encrypted_hash("super_encrypted_hash");
        }
        source.insert("unrelated".to_owned(), Value::String("value".to_owned()));

        let mut dest = Dict::new();
        DictionaryHashStoreContents::copy_contents(&source, &mut dest);
        assert!(!dest.contains_key("unrelated"));

        let contents = DictionaryHashStoreContents::new(&mut dest);
        assert_eq!(
            contents
                .get_atomic_pref_authenticator("atomic.pref")
                .as_deref(),
            Some("atomic_mac")
        );
        assert_eq!(
            contents.get_split_pref_authenticators("split.pref"),
            Some(BTreeMap::from([("key".to_owned(), "split_mac".to_owned())]))
        );
        assert_eq!(contents.get_super_hmac(), "super_mac");
        assert_eq!(contents.get_super_encrypted_hash(), "super_encrypted_hash");

        // Copying from a dict with no hash store contents adds nothing.
        let mut empty_dest = Dict::new();
        DictionaryHashStoreContents::copy_contents(&Dict::new(), &mut empty_dest);
        assert!(empty_dest.is_empty());
    }

    #[test]
    fn split_authenticators_must_be_strings() {
        let mut storage = Dict::new();
        set_by_dotted_path(
            &mut storage,
            "protection.macs.split.pref",
            Value::Dict(Dict::from([
                ("good".to_owned(), Value::String("mac".to_owned())),
                ("bad".to_owned(), Value::Int(1)),
            ])),
        );
        let contents = DictionaryHashStoreContents::new(&mut storage);
        // A value that is not a string fails the whole read, with no partial map.
        assert_eq!(contents.get_split_pref_authenticators("split.pref"), None);
    }
}
