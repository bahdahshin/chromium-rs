// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The registration methods of `PrefRegistrySimple` that the Safe Browsing
//! prefs use, as a trait.
//!
//! The C++ functions take a `PrefRegistrySimple*`. A `PrefService` is built on
//! an `Rc<PrefRegistry>`, and `PrefRegistrySimple` does not give that registry
//! up. So the registration functions of this crate take any registry that
//! implements [`SimplePrefRegistry`]. It is implemented for
//! `PrefRegistrySimple` by delegation, and for `PrefRegistry` with the same
//! stored values and [`RegisteredPrefType`]s as `PrefRegistrySimple` uses.

use chromium_base::time::Time;
use chromium_base::value::{Dict, List, Value};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// The simple registration methods of `PrefRegistrySimple`.
pub trait SimplePrefRegistry {
    fn register_boolean_pref(&self, path: &str, default_value: bool, flags: u32);
    fn register_integer_pref(&self, path: &str, default_value: i32, flags: u32);
    fn register_string_pref(&self, path: &str, default_value: &str, flags: u32);
    fn register_list_pref(&self, path: &str, flags: u32);
    fn register_dictionary_pref(&self, path: &str, flags: u32);
    fn register_int64_pref(&self, path: &str, default_value: i64, flags: u32);
    fn register_time_pref(&self, path: &str, default_value: Time, flags: u32);
}

impl SimplePrefRegistry for PrefRegistrySimple {
    fn register_boolean_pref(&self, path: &str, default_value: bool, flags: u32) {
        PrefRegistrySimple::register_boolean_pref(self, path, default_value, flags);
    }
    fn register_integer_pref(&self, path: &str, default_value: i32, flags: u32) {
        PrefRegistrySimple::register_integer_pref(self, path, default_value, flags);
    }
    fn register_string_pref(&self, path: &str, default_value: &str, flags: u32) {
        PrefRegistrySimple::register_string_pref(self, path, default_value, flags);
    }
    fn register_list_pref(&self, path: &str, flags: u32) {
        PrefRegistrySimple::register_list_pref(self, path, flags);
    }
    fn register_dictionary_pref(&self, path: &str, flags: u32) {
        PrefRegistrySimple::register_dictionary_pref(self, path, flags);
    }
    fn register_int64_pref(&self, path: &str, default_value: i64, flags: u32) {
        PrefRegistrySimple::register_int64_pref(self, path, default_value, flags);
    }
    fn register_time_pref(&self, path: &str, default_value: Time, flags: u32) {
        PrefRegistrySimple::register_time_pref(self, path, default_value, flags);
    }
}

impl SimplePrefRegistry for PrefRegistry {
    fn register_boolean_pref(&self, path: &str, default_value: bool, flags: u32) {
        self.register_preference(
            path,
            Value::Bool(default_value),
            flags,
            RegisteredPrefType::Other,
        );
    }
    fn register_integer_pref(&self, path: &str, default_value: i32, flags: u32) {
        self.register_preference(
            path,
            Value::Int(default_value),
            flags,
            RegisteredPrefType::Other,
        );
    }
    fn register_string_pref(&self, path: &str, default_value: &str, flags: u32) {
        self.register_preference(
            path,
            Value::String(default_value.to_owned()),
            flags,
            RegisteredPrefType::Other,
        );
    }
    fn register_list_pref(&self, path: &str, flags: u32) {
        self.register_preference(
            path,
            Value::List(List::new()),
            flags,
            RegisteredPrefType::Other,
        );
    }
    fn register_dictionary_pref(&self, path: &str, flags: u32) {
        self.register_preference(
            path,
            Value::Dict(Dict::new()),
            flags,
            RegisteredPrefType::Other,
        );
    }
    fn register_int64_pref(&self, path: &str, default_value: i64, flags: u32) {
        self.register_preference(
            path,
            Value::String(default_value.to_string()),
            flags,
            RegisteredPrefType::Int64,
        );
    }
    fn register_time_pref(&self, path: &str, default_value: Time, flags: u32) {
        let micros = default_value.since_origin().in_micros();
        self.register_preference(
            path,
            Value::String(micros.to_string()),
            flags,
            RegisteredPrefType::Time,
        );
    }
}
