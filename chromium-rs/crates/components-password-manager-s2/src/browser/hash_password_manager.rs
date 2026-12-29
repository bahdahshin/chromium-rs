// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/hash_password_manager.h`
//! and `.cc`: keeps salted hashes of passwords in the preferences, encrypted
//! with the `os_crypt_async` encryptor.
//!
//! Differences that the constructor shows (the C++ class takes only the
//! encryptor): the primitives for scrypt, the random bytes and the clock come
//! from the caller, since no crate supplies them to this class. The C++ code
//! reads `base::Time::Now()`, and the password hashes use the caller's
//! primitives.

use super::password_hash_data::{are_usernames_same, canonicalize_username, PasswordHashData};
use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::strings::{base64_decode, base64_encode, string_to_int};
use chromium_base::time::{Clock, Time};
use chromium_base::value::{Dict, List, Value};
use components_password_manager_s1::common::password_manager_pref_names::{
    LOCAL_PASSWORD_HASH_DATA_LIST, PASSWORD_HASH_DATA_LIST,
};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedListPrefUpdate;
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;
use crypto_s1::primitives::Primitives;
use std::sync::Arc;
use third_party_api::crypto::SecureRandom;

/// The separator between the length and the salt of a password.
const SEPARATOR: u8 = b'.';
/// The dictionary keys of a saved password hash.
const HASH_FIELD_KEY: &str = "hash";
const LAST_SIGNIN_TIME_FIELD_KEY: &str = "last_signin";
const LENGTH_AND_SALT_FIELD_KEY: &str = "salt_length";
const USERNAME_FIELD_KEY: &str = "username";
const IS_GAIA_FIELD_KEY: &str = "is_gaia";
/// At most this many Gaia password hashes are kept.
const MAX_PASSWORD_HASH_DATA_DICT_SIZE: usize = 5;

/// `LengthAndSaltToString(salt, password_length)`: the length, a `.`, and the
/// salt.
fn length_and_salt_to_string(salt: &[u8], password_length: usize) -> Vec<u8> {
    let mut out = password_length.to_string().into_bytes();
    out.push(SEPARATOR);
    out.extend_from_slice(salt);
    out
}

/// `StringToLengthAndSalt(s, &password_length, &salt)`.
fn string_to_length_and_salt(s: &[u8]) -> Option<(usize, Vec<u8>)> {
    let separator_index = s.iter().position(|&byte| byte == SEPARATOR)?;
    let prefix = s.get(..separator_index)?;
    let salt = s.get(separator_index + 1..)?;
    if salt.is_empty() {
        return None;
    }
    let prefix = std::str::from_utf8(prefix).ok()?;
    let password_length = string_to_int::<usize>(prefix)?;
    Some((password_length, salt.to_vec()))
}

/// The last sign-in time of a saved entry, in seconds. An entry without one
/// counts as the oldest.
fn last_signin_time(entry: &Value) -> f64 {
    entry
        .as_dict()
        .and_then(|dict| dict.get(LAST_SIGNIN_TIME_FIELD_KEY))
        .and_then(Value::as_double)
        .unwrap_or(f64::NEG_INFINITY)
}

/// `HashPasswordManager`: saves and retrieves the hashes of passwords.
///
/// Callers set the preference services with [`HashPasswordManager::set_prefs`]
/// and [`HashPasswordManager::set_local_prefs`] before the other methods are
/// used. The preference services are not owned.
pub struct HashPasswordManager<'a> {
    encryptor: Arc<Encryptor>,
    primitives: &'a dyn Primitives,
    rng: &'a dyn SecureRandom,
    clock: &'a dyn Clock,
    /// The profile preferences, which hold the Gaia password hashes.
    prefs: Option<&'a PrefService>,
    /// The local state preferences, which hold the enterprise password hashes.
    local_prefs: Option<&'a PrefService>,
    /// Callbacks for when the `PASSWORD_HASH_DATA_LIST` preference might have
    /// changed. They run only when the sign-in is not the first change to that
    /// list and saving the password hash succeeded.
    state_callback_list: CallbackList<str>,
}

impl<'a> HashPasswordManager<'a> {
    /// `HashPasswordManager(encryptor)`, with the primitives, the random bytes
    /// and the clock that the hashes use.
    pub fn new(
        encryptor: Arc<Encryptor>,
        primitives: &'a dyn Primitives,
        rng: &'a dyn SecureRandom,
        clock: &'a dyn Clock,
    ) -> Self {
        Self {
            encryptor,
            primitives,
            rng,
            clock,
            prefs: None,
            local_prefs: None,
            state_callback_list: CallbackList::default(),
        }
    }

    /// `set_prefs(prefs)`: sets the profile preferences and returns the old
    /// ones.
    pub fn set_prefs(&mut self, prefs: Option<&'a PrefService>) -> Option<&'a PrefService> {
        std::mem::replace(&mut self.prefs, prefs)
    }

    /// `set_local_prefs(local_prefs)`.
    pub fn set_local_prefs(&mut self, local_prefs: Option<&'a PrefService>) {
        self.local_prefs = local_prefs;
    }

    /// `SavePasswordHash(username, password, is_gaia_password)`.
    ///
    /// When a hash of the same username and password is already saved, only its
    /// last sign-in time is updated. Otherwise the password is hashed and saved.
    /// `password` is UTF-16, as the C++ `std::u16string` is.
    ///
    /// # Panics
    ///
    /// Panics if the preferences are not set, as the C++ `CHECK` does.
    pub fn save_password_hash(
        &self,
        username: &str,
        password: &[u16],
        is_gaia_password: bool,
    ) -> bool {
        self.check_prefs(is_gaia_password);
        // If a password hash for `username` is saved already, and `password` is
        // unchanged, no need to save it again. The last sign-in time is updated
        // instead.
        let now = self.now_seconds();
        let updated = self.with_list_update(is_gaia_password, |list| {
            for entry in list.iter_mut() {
                if !are_usernames_same(
                    &self.get_and_decrypt_field(entry, USERNAME_FIELD_KEY),
                    self.is_gaia_password(entry),
                    username,
                    is_gaia_password,
                ) {
                    continue;
                }
                let matches = self
                    .convert_to_password_hash_data(entry)
                    .is_some_and(|existing| {
                        existing.matches_password(
                            username,
                            password,
                            is_gaia_password,
                            self.primitives,
                        )
                    });
                if matches {
                    if let Some(dict) = entry.as_dict_mut() {
                        dict.insert(LAST_SIGNIN_TIME_FIELD_KEY.to_string(), Value::Double(now));
                    }
                    return true;
                }
            }
            false
        });
        if updated {
            return true;
        }

        // A password hash does not exist yet on the first sign-in.
        let is_first_sign_in = !self.has_password_hash(username, is_gaia_password);
        let is_saved = self.save_password_hash_data(&PasswordHashData::new(
            username.to_string(),
            password,
            true,
            is_gaia_password,
            self.primitives,
            self.rng,
        ));

        // The only callback in this list is CheckGaiaPasswordChangeForAllSignedInUsers,
        // which is in ChromePasswordProtectionService. It is told only when a
        // user has changed their password: an existing password hash has to be in
        // the store already, and the save has to succeed.
        if !is_first_sign_in && is_saved {
            self.state_callback_list.notify(username);
        }
        is_saved
    }

    /// `SavePasswordHash(password_hash_data)`: saves the hash when it is forced
    /// or when no hash for the same username is saved yet.
    pub fn save_password_hash_data(&self, password_hash_data: &PasswordHashData) -> bool {
        let should_save = password_hash_data.force_update
            || !self.has_password_hash(
                &password_hash_data.username,
                password_hash_data.is_gaia_password,
            );
        should_save && self.encrypt_and_save(password_hash_data)
    }

    /// `ClearSavedPasswordHash(username, is_gaia_password)`.
    ///
    /// # Panics
    ///
    /// Panics if the preferences are not set.
    pub fn clear_saved_password_hash(&self, username: &str, is_gaia_password: bool) {
        self.check_prefs(is_gaia_password);
        self.with_list_update(is_gaia_password, |list| {
            list.retain(|entry| {
                !are_usernames_same(
                    &self.get_and_decrypt_field(entry, USERNAME_FIELD_KEY),
                    self.is_gaia_password(entry),
                    username,
                    is_gaia_password,
                )
            });
        });
    }

    /// `ClearAllPasswordHash(is_gaia_password)`: clears all Gaia password hashes
    /// when `is_gaia_password` is true, and all enterprise password hashes
    /// otherwise.
    ///
    /// # Panics
    ///
    /// Panics if the preferences are not set.
    pub fn clear_all_password_hash(&self, is_gaia_password: bool) {
        self.check_prefs(is_gaia_password);
        let wanted = is_gaia_password.to_string();
        self.with_list_update(is_gaia_password, |list| {
            list.retain(|entry| self.get_and_decrypt_field(entry, IS_GAIA_FIELD_KEY) != wanted);
        });
    }

    /// `ClearAllNonGmailPasswordHash()`: clears the Gaia password hashes that
    /// are not for a gmail account, and then all enterprise password hashes.
    ///
    /// # Panics
    ///
    /// Panics if the preferences are not set.
    pub fn clear_all_non_gmail_password_hash(&self) {
        assert!(self.prefs.is_some(), "CHECK(prefs_) failed");
        self.with_list_update(true, |list| {
            list.retain(|entry| {
                if self.get_and_decrypt_field(entry, IS_GAIA_FIELD_KEY) == "false" {
                    return true;
                }
                let username = self.get_and_decrypt_field(entry, USERNAME_FIELD_KEY);
                let email = canonicalize_username(&username, true);
                email.contains("@gmail.com")
            });
        });
        self.clear_all_password_hash(false);
    }

    /// `RetrieveAllPasswordHashes()`: the Gaia password hashes, then the
    /// enterprise password hashes. Empty when there are none.
    ///
    /// # Panics
    ///
    /// Panics if the profile preferences are not set.
    pub fn retrieve_all_password_hashes(&self) -> Vec<PasswordHashData> {
        assert!(self.prefs.is_some(), "CHECK(prefs_) failed");
        let mut result = Vec::new();
        // The local state preferences are needed for the enterprise hashes.
        let Some(local_prefs) = self.local_prefs else {
            return result;
        };
        // Each list is read only when it is set, to avoid returning an empty
        // pref value.
        if let Some(prefs) = self.prefs {
            if prefs.has_pref_path(PASSWORD_HASH_DATA_LIST) {
                result = self.retrieve_all_password_hashes_internal(
                    &prefs.get_list(PASSWORD_HASH_DATA_LIST),
                );
            }
        }
        if local_prefs.has_pref_path(LOCAL_PASSWORD_HASH_DATA_LIST) {
            let enterprise_result = self.retrieve_all_password_hashes_internal(
                &local_prefs.get_list(LOCAL_PASSWORD_HASH_DATA_LIST),
            );
            result.extend(enterprise_result);
        }
        result
    }

    /// `RetrievePasswordHash(username, is_gaia_password)`: the saved hash for
    /// `username`, or `None`.
    ///
    /// # Panics
    ///
    /// Panics if the profile preferences are not set.
    pub fn retrieve_password_hash(
        &self,
        username: &str,
        is_gaia_password: bool,
    ) -> Option<PasswordHashData> {
        assert!(self.prefs.is_some(), "CHECK(prefs_) failed");
        if username.is_empty() {
            return None;
        }
        let hash_list = self.get_pref_list(is_gaia_password)?;
        hash_list
            .iter()
            .find(|entry| {
                are_usernames_same(
                    &self.get_and_decrypt_field(entry, USERNAME_FIELD_KEY),
                    self.is_gaia_password(entry),
                    username,
                    is_gaia_password,
                )
            })
            .and_then(|entry| self.convert_to_password_hash_data(entry))
    }

    /// `HasPasswordHash(username, is_gaia_password)`: whether a hash for
    /// `username` and `is_gaia_password` is saved.
    ///
    /// # Panics
    ///
    /// Panics if the preferences are not set.
    pub fn has_password_hash(&self, username: &str, is_gaia_password: bool) -> bool {
        self.check_prefs(is_gaia_password);
        if username.is_empty() {
            return false;
        }
        let Some(hash_list) = self.get_pref_list(is_gaia_password) else {
            return false;
        };
        hash_list.iter().any(|entry| {
            are_usernames_same(
                &self.get_and_decrypt_field(entry, USERNAME_FIELD_KEY),
                self.is_gaia_password(entry),
                username,
                is_gaia_password,
            )
        })
    }

    /// `RegisterStateCallback(callback)`: `callback` runs with the username when
    /// the password hashes might have changed. It runs until the subscription is
    /// dropped.
    pub fn register_state_callback(&self, callback: impl Fn(&str) + 'static) -> Subscription {
        self.state_callback_list.add(callback)
    }

    /// `MigrateEnterprisePasswordHashes()`: moves the enterprise password hashes
    /// from the profile storage to the local state storage.
    ///
    /// # Panics
    ///
    /// Panics if the profile preferences are not set.
    pub fn migrate_enterprise_password_hashes(&self) {
        assert!(self.prefs.is_some(), "CHECK(prefs_) failed");
        // Ensure the local pref has been registered before going on.
        let Some(local_prefs) = self.local_prefs else {
            return;
        };
        if local_prefs
            .find_preference(LOCAL_PASSWORD_HASH_DATA_LIST)
            .is_none()
        {
            return;
        }
        self.with_list_update(true, |profile_list| {
            self.with_list_update(false, |enterprise_list| {
                let mut kept = Vec::with_capacity(profile_list.len());
                for entry in profile_list.drain(..) {
                    if self.is_gaia_password(&entry) {
                        kept.push(entry);
                    } else {
                        enterprise_list.push(entry);
                    }
                }
                *profile_list = kept;
            });
        });
    }

    /// `ConvertToPasswordHashData(dict)`: reads a saved entry. `None` when a
    /// field is missing or cannot be decrypted.
    pub fn convert_to_password_hash_data(&self, dict: &Value) -> Option<PasswordHashData> {
        let username = self.get_and_decrypt_field(dict, USERNAME_FIELD_KEY);
        if username.is_empty() {
            return None;
        }
        let hash = string_to_int::<u64>(&self.get_and_decrypt_field(dict, HASH_FIELD_KEY))?;
        let (length, salt) =
            string_to_length_and_salt(&self.decrypt_field_bytes(dict, LENGTH_AND_SALT_FIELD_KEY))?;
        let is_gaia_password = self.is_gaia_password(dict);
        Some(PasswordHashData {
            username,
            length,
            salt,
            hash,
            force_update: false,
            is_gaia_password,
        })
    }

    /// `EncryptAndSave(password_hash_data)`: encrypts the fields and appends
    /// the entry to the list. An older entry for the same username is replaced,
    /// and when the list is full the oldest Gaia entry is removed.
    fn encrypt_and_save(&self, password_hash_data: &PasswordHashData) -> bool {
        self.check_prefs(password_hash_data.is_gaia_password);
        if password_hash_data.username.is_empty() {
            return false;
        }
        let encrypted_username = self.encrypt_string(
            canonicalize_username(
                &password_hash_data.username,
                password_hash_data.is_gaia_password,
            )
            .as_bytes(),
        );
        if encrypted_username.is_empty() {
            return false;
        }
        let encrypted_hash = self.encrypt_string(password_hash_data.hash.to_string().as_bytes());
        if encrypted_hash.is_empty() {
            return false;
        }
        let encrypted_length_and_salt = self.encrypt_string(&length_and_salt_to_string(
            &password_hash_data.salt,
            password_hash_data.length,
        ));
        if encrypted_length_and_salt.is_empty() {
            return false;
        }
        let encrypted_is_gaia_value =
            self.encrypt_string(password_hash_data.is_gaia_password.to_string().as_bytes());
        if encrypted_is_gaia_value.is_empty() {
            return false;
        }

        let mut entry = Dict::new();
        entry.insert(
            USERNAME_FIELD_KEY.to_string(),
            Value::String(encrypted_username),
        );
        entry.insert(HASH_FIELD_KEY.to_string(), Value::String(encrypted_hash));
        entry.insert(
            LENGTH_AND_SALT_FIELD_KEY.to_string(),
            Value::String(encrypted_length_and_salt),
        );
        entry.insert(
            IS_GAIA_FIELD_KEY.to_string(),
            Value::String(encrypted_is_gaia_value),
        );
        entry.insert(
            LAST_SIGNIN_TIME_FIELD_KEY.to_string(),
            Value::Double(self.now_seconds()),
        );

        self.with_list_update(password_hash_data.is_gaia_password, |update_list| {
            let before = update_list.len();
            update_list.retain(|dict| {
                !are_usernames_same(
                    &self.get_and_decrypt_field(dict, USERNAME_FIELD_KEY),
                    self.is_gaia_password(dict),
                    &password_hash_data.username,
                    password_hash_data.is_gaia_password,
                )
            });
            let num_erased = before - update_list.len();
            if num_erased == 0 && update_list.len() >= MAX_PASSWORD_HASH_DATA_DICT_SIZE {
                // Erase the oldest sign-in password hash data. As std::min_element,
                // the first of several equal entries is the one that goes.
                let mut oldest: Option<(usize, f64)> = None;
                for (index, item) in update_list.iter().enumerate() {
                    let time = last_signin_time(item);
                    match oldest {
                        Some((_, best)) if time >= best => {}
                        _ => oldest = Some((index, time)),
                    }
                }
                if let Some((index, _)) = oldest {
                    update_list.remove(index);
                }
            }
            update_list.push(Value::Dict(entry));
        });
        true
    }

    /// `RetrieveAllPasswordHashesInternal(hash_list)`.
    fn retrieve_all_password_hashes_internal(&self, hash_list: &List) -> Vec<PasswordHashData> {
        hash_list
            .iter()
            .filter_map(|entry| self.convert_to_password_hash_data(entry))
            .collect()
    }

    /// `GetPrefList(is_gaia_password)`: a copy of the list, or `None` when it is
    /// not set.
    fn get_pref_list(&self, is_gaia_password: bool) -> Option<List> {
        if !is_gaia_password {
            // The local state list is only read when it is set.
            let local_prefs = self.local_prefs?;
            if !local_prefs.has_pref_path(LOCAL_PASSWORD_HASH_DATA_LIST) {
                return None;
            }
            return Some(local_prefs.get_list(LOCAL_PASSWORD_HASH_DATA_LIST));
        }
        let prefs = self.prefs?;
        if !prefs.has_pref_path(PASSWORD_HASH_DATA_LIST) {
            return None;
        }
        Some(prefs.get_list(PASSWORD_HASH_DATA_LIST))
    }

    /// Runs `update` on the saved list, and writes the changes back. This is
    /// `GetScopedListPrefUpdate` followed by the use of the update.
    fn with_list_update<R>(
        &self,
        is_gaia_password: bool,
        update: impl FnOnce(&mut List) -> R,
    ) -> R {
        let (prefs, path) = if is_gaia_password {
            (self.prefs, PASSWORD_HASH_DATA_LIST)
        } else {
            (self.local_prefs, LOCAL_PASSWORD_HASH_DATA_LIST)
        };
        assert!(prefs.is_some(), "{path} needs its PrefService");
        match prefs {
            Some(prefs) => ScopedListPrefUpdate::new(prefs, path).get(update),
            // Not reached: the assertion above stops first.
            None => update(&mut Vec::new()),
        }
    }

    /// `CheckPrefs(is_gaia_password)`.
    ///
    /// # Panics
    ///
    /// Panics if the profile preferences are not set, or, for an enterprise
    /// password, if the local state preferences are not set.
    fn check_prefs(&self, is_gaia_password: bool) {
        assert!(self.prefs.is_some(), "CHECK(prefs_) failed");
        if !is_gaia_password {
            assert!(self.local_prefs.is_some(), "CHECK(local_prefs_) failed");
        }
    }

    /// `DecryptBase64String(encrypted_base64_string)`: the plain text, or an
    /// empty value when decryption fails.
    fn decrypt_base64_string(&self, encrypted_base64_string: &str) -> Vec<u8> {
        if encrypted_base64_string.is_empty() {
            return Vec::new();
        }
        let Some(encrypted) = base64_decode(encrypted_base64_string) else {
            return Vec::new();
        };
        let mut plain_text = Vec::new();
        if !self
            .encryptor
            .decrypt_string(&encrypted, &mut plain_text, None)
        {
            return Vec::new();
        }
        plain_text
    }

    /// `EncryptString(plain_text)`: the encrypted text in base64, or an empty
    /// string when encryption fails.
    fn encrypt_string(&self, plain_text: &[u8]) -> String {
        match self.encryptor.encrypt_string(plain_text) {
            Some(encrypted) => base64_encode(&encrypted),
            None => String::new(),
        }
    }

    /// `GetAndDecryptField(dict, field_key)`, as bytes. Empty when the field is
    /// missing or cannot be decrypted.
    fn decrypt_field_bytes(&self, dict: &Value, field_key: &str) -> Vec<u8> {
        match dict.as_dict().and_then(|dict| dict.get(field_key)) {
            Some(Value::String(encrypted)) => self.decrypt_base64_string(encrypted),
            _ => Vec::new(),
        }
    }

    /// `GetAndDecryptField(dict, field_key)`, as text. Empty when the field is
    /// missing, cannot be decrypted, or is not UTF-8.
    fn get_and_decrypt_field(&self, dict: &Value, field_key: &str) -> String {
        String::from_utf8(self.decrypt_field_bytes(dict, field_key)).unwrap_or_default()
    }

    /// `IsGaiaPassword(dict)`.
    fn is_gaia_password(&self, dict: &Value) -> bool {
        self.get_and_decrypt_field(dict, IS_GAIA_FIELD_KEY) == "true"
    }

    /// `base::Time::Now().InSecondsFSinceUnixEpoch()`: the current time, in
    /// seconds since the Unix epoch, with the fraction.
    fn now_seconds(&self) -> f64 {
        (self.clock.now() - Time::UNIX_EPOCH).in_secs_f64()
    }
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests;
