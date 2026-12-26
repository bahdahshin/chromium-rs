// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/saml_password_attributes.h`
//! and `.cc`: the password attributes that the SAML identity provider sends during
//! sign-in, read from and written to the profile prefs.
//!
//! The C++ code takes `PrefService`. Here the four operations it uses are the
//! trait [`SamlPrefs`], which `components-prefs-s2` implements.

use chromium_base::strings::string_to_int;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::Dict;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

const MODIFIED_TIME_KEY: &str = "modifiedTime";
const EXPIRATION_TIME_KEY: &str = "expirationTime";
const PASSWORD_CHANGE_URL_KEY: &str = "passwordChangeUrl";

/// The preference paths, `prefs::kSamlPassword*` in `ash/constants/ash_pref_names.h`.
const MODIFIED_TIME_PREF: &str = ash_constants_s2::ash_pref_names::SAML_PASSWORD_MODIFIED_TIME;
const EXPIRATION_TIME_PREF: &str = ash_constants_s2::ash_pref_names::SAML_PASSWORD_EXPIRATION_TIME;
const PASSWORD_CHANGE_URL_PREF: &str = ash_constants_s2::ash_pref_names::SAML_PASSWORD_CHANGE_URL;

/// The pref operations of `PrefService` that the attributes use.
pub trait SamlPrefs {
    /// `GetTime(path)`.
    fn get_time(&self, path: &str) -> Time;
    /// `GetString(path)`.
    fn get_string(&self, path: &str) -> String;
    /// `SetTime(path, value)`.
    fn set_time(&self, path: &str, value: Time);
    /// `SetString(path, value)`.
    fn set_string(&self, path: &str, value: &str);
    /// `ClearPref(path)`.
    fn clear_pref(&self, path: &str);
}

impl SamlPrefs for PrefService {
    fn get_time(&self, path: &str) -> Time {
        PrefService::get_time(self, path)
    }
    fn get_string(&self, path: &str) -> String {
        PrefService::get_string(self, path)
    }
    fn set_time(&self, path: &str, value: Time) {
        PrefService::set_time(self, path, value);
    }
    fn set_string(&self, path: &str, value: &str) {
        PrefService::set_string(self, path, value);
    }
    fn clear_pref(&self, path: &str) {
        PrefService::clear_pref(self, path);
    }
}

/// `ash::SamlPasswordAttributes`. Holds the attributes about a user's password
/// that the IdP provides. The IdP need not set any of them, so each may be
/// missing: a null [`Time`] or an empty URL means "not set".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SamlPasswordAttributes {
    modified_time: Time,
    expiration_time: Time,
    password_change_url: String,
}

/// `ReadJsTime`: parses a time in milliseconds since the Unix epoch. A string that
/// is not an integer gives a null time.
fn read_js_time(input: &str) -> Time {
    match string_to_int::<i64>(input) {
        Some(millis) => Time::UNIX_EPOCH + TimeDelta::from_millis(millis),
        None => Time::default(),
    }
}

impl SamlPasswordAttributes {
    /// `SamlPasswordAttributes(modified_time, expiration_time, password_change_url)`.
    pub fn new(modified_time: Time, expiration_time: Time, password_change_url: &str) -> Self {
        Self {
            modified_time,
            expiration_time,
            password_change_url: password_change_url.to_owned(),
        }
    }

    /// `RegisterProfilePrefs`.
    pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
        registry.register_time_pref(MODIFIED_TIME_PREF, Time::default(), 0);
        registry.register_time_pref(EXPIRATION_TIME_PREF, Time::default(), 0);
        registry.register_string_pref(PASSWORD_CHANGE_URL_PREF, "", 0);
    }

    /// `FromJs`: reads a PasswordAttributes object from saml_password_attributes.js.
    /// A key that is missing or is not a string is not set.
    pub fn from_js(js_object: &Dict) -> Self {
        let string_value = |key: &str| js_object.get(key).and_then(|value| value.as_str());
        let modified_time = string_value(MODIFIED_TIME_KEY)
            .map(read_js_time)
            .unwrap_or_default();
        let expiration_time = string_value(EXPIRATION_TIME_KEY)
            .map(read_js_time)
            .unwrap_or_default();
        let password_change_url = string_value(PASSWORD_CHANGE_URL_KEY).unwrap_or_default();
        Self::new(modified_time, expiration_time, password_change_url)
    }

    /// `LoadFromPrefs`.
    pub fn load_from_prefs<P: SamlPrefs + ?Sized>(prefs: &P) -> Self {
        Self::new(
            prefs.get_time(MODIFIED_TIME_PREF),
            prefs.get_time(EXPIRATION_TIME_PREF),
            &prefs.get_string(PASSWORD_CHANGE_URL_PREF),
        )
    }

    /// `SaveToPrefs`: a missing attribute clears its pref.
    pub fn save_to_prefs<P: SamlPrefs + ?Sized>(&self, prefs: &P) {
        if self.has_modified_time() {
            prefs.set_time(MODIFIED_TIME_PREF, self.modified_time);
        } else {
            prefs.clear_pref(MODIFIED_TIME_PREF);
        }
        if self.has_expiration_time() {
            prefs.set_time(EXPIRATION_TIME_PREF, self.expiration_time);
        } else {
            prefs.clear_pref(EXPIRATION_TIME_PREF);
        }
        if self.has_password_change_url() {
            prefs.set_string(PASSWORD_CHANGE_URL_PREF, &self.password_change_url);
        } else {
            prefs.clear_pref(PASSWORD_CHANGE_URL_PREF);
        }
    }

    /// `DeleteFromPrefs`: saves empty attributes.
    pub fn delete_from_prefs<P: SamlPrefs + ?Sized>(prefs: &P) {
        Self::default().save_to_prefs(prefs);
    }

    pub fn has_modified_time(&self) -> bool {
        !self.modified_time.is_null()
    }

    pub fn modified_time(&self) -> Time {
        self.modified_time
    }

    pub fn has_expiration_time(&self) -> bool {
        !self.expiration_time.is_null()
    }

    pub fn expiration_time(&self) -> Time {
        self.expiration_time
    }

    pub fn has_password_change_url(&self) -> bool {
        !self.password_change_url.is_empty()
    }

    pub fn password_change_url(&self) -> &str {
        &self.password_change_url
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    const MODIFIED: i64 = 155_083_625_842;
    const MODIFIED_STR: &str = "155083625842";
    const EXPIRATION: i64 = 155_083_625_842;
    const EXPIRATION_STR: &str = "155083625842";
    const PASSWORD_CHANGE_URL: &str = "https://example.com/adfs/portal/updatepassword/";

    /// An in-memory pref store for the tests. A pref that was never set reads
    /// as null or empty, the value the attributes register as default.
    #[derive(Default)]
    struct MemoryPrefs {
        times: RefCell<BTreeMap<String, Time>>,
        strings: RefCell<BTreeMap<String, String>>,
    }

    impl SamlPrefs for MemoryPrefs {
        fn get_time(&self, path: &str) -> Time {
            self.times.borrow().get(path).copied().unwrap_or_default()
        }
        fn get_string(&self, path: &str) -> String {
            self.strings.borrow().get(path).cloned().unwrap_or_default()
        }
        fn set_time(&self, path: &str, value: Time) {
            self.times.borrow_mut().insert(path.to_owned(), value);
        }
        fn set_string(&self, path: &str, value: &str) {
            self.strings
                .borrow_mut()
                .insert(path.to_owned(), value.to_owned());
        }
        fn clear_pref(&self, path: &str) {
            self.times.borrow_mut().remove(path);
            self.strings.borrow_mut().remove(path);
        }
    }

    fn expect_empty(attrs: &SamlPasswordAttributes) {
        assert!(!attrs.has_modified_time());
        assert!(!attrs.has_expiration_time());
        assert!(!attrs.has_password_change_url());
    }

    fn millis(n: i64) -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_millis(n)
    }

    #[test]
    fn from_js() {
        let mut dict = Dict::new();
        let attrs = SamlPasswordAttributes::from_js(&dict);
        expect_empty(&attrs);

        dict.insert(MODIFIED_TIME_KEY.to_owned(), Value::String(String::new()));
        dict.insert(EXPIRATION_TIME_KEY.to_owned(), Value::String(String::new()));
        dict.insert(
            PASSWORD_CHANGE_URL_KEY.to_owned(),
            Value::String(String::new()),
        );
        let attrs = SamlPasswordAttributes::from_js(&dict);
        expect_empty(&attrs);

        dict.insert(
            MODIFIED_TIME_KEY.to_owned(),
            Value::String(MODIFIED_STR.to_owned()),
        );
        dict.insert(
            EXPIRATION_TIME_KEY.to_owned(),
            Value::String(EXPIRATION_STR.to_owned()),
        );
        dict.insert(
            PASSWORD_CHANGE_URL_KEY.to_owned(),
            Value::String(PASSWORD_CHANGE_URL.to_owned()),
        );
        let attrs = SamlPasswordAttributes::from_js(&dict);
        assert_eq!(millis(MODIFIED), attrs.modified_time());
        assert_eq!(millis(EXPIRATION), attrs.expiration_time());
        assert_eq!(PASSWORD_CHANGE_URL, attrs.password_change_url());

        dict.insert(
            PASSWORD_CHANGE_URL_KEY.to_owned(),
            Value::String(String::new()),
        );
        let attrs = SamlPasswordAttributes::from_js(&dict);
        assert_eq!(millis(MODIFIED), attrs.modified_time());
        assert_eq!(millis(EXPIRATION), attrs.expiration_time());
        assert!(!attrs.has_password_change_url());
    }

    #[test]
    fn prefs_serialization() {
        let prefs = MemoryPrefs::default();
        let registry = PrefRegistrySimple::new();
        SamlPasswordAttributes::register_profile_prefs(&registry);

        let modified_time = millis(MODIFIED);
        let expiration_time = millis(EXPIRATION);
        let original =
            SamlPasswordAttributes::new(modified_time, expiration_time, PASSWORD_CHANGE_URL);
        original.save_to_prefs(&prefs);

        let loaded = SamlPasswordAttributes::load_from_prefs(&prefs);
        assert_eq!(modified_time, loaded.modified_time());
        assert_eq!(expiration_time, loaded.expiration_time());
        assert_eq!(PASSWORD_CHANGE_URL, loaded.password_change_url());

        SamlPasswordAttributes::delete_from_prefs(&prefs);
        let loaded = SamlPasswordAttributes::load_from_prefs(&prefs);
        expect_empty(&loaded);
    }
}
