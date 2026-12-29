// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `PrefRegistrySimple`, from `components/prefs/pref_registry_simple.h`.
//!
//! `base::i18n::LanguageTag` is not in the crates. The part of it that this
//! file uses, the canonical tag string, is the [`LanguageTag`] trait, which the
//! caller implements.

use crate::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use crate::{Dict, List, Value};
use chromium_base::time::{Time, TimeDelta};
use std::path::Path;

/// A `PrefRegistry` with methods for the simple value types.
#[derive(Default)]
pub struct PrefRegistrySimple {
    registry: PrefRegistry,
}

/// The part of `base::i18n::LanguageTag` that the registration needs: the tag
/// as a BCP 47 string. The C++ class validates and canonicalizes the tag. It is
/// not in the crates, so the caller supplies a value of this trait.
pub trait LanguageTag {
    /// `LanguageTag::tag_string()`: the canonical tag, such as "en-US".
    fn tag_string(&self) -> &str;
}

/// `base::i18n::LanguageTagToValue()`: the tag as a string value.
pub fn language_tag_to_value(tag: &dyn LanguageTag) -> Value {
    Value::String(tag.tag_string().to_string())
}

impl PrefRegistrySimple {
    pub fn new() -> Self {
        Self::default()
    }

    /// The underlying registry, for the methods of `PrefRegistry`.
    pub fn registry(&self) -> &PrefRegistry {
        &self.registry
    }

    fn register(&self, path: &str, value: Value, flags: u32, pref_type: RegisteredPrefType) {
        self.registry
            .register_preference(path, value, flags, pref_type);
    }

    pub fn register_boolean_pref(&self, path: &str, default_value: bool, flags: u32) {
        self.register(
            path,
            Value::Bool(default_value),
            flags,
            RegisteredPrefType::Other,
        );
    }

    pub fn register_integer_pref(&self, path: &str, default_value: i32, flags: u32) {
        self.register(
            path,
            Value::Int(default_value),
            flags,
            RegisteredPrefType::Other,
        );
    }

    pub fn register_double_pref(&self, path: &str, default_value: f64, flags: u32) {
        self.register(
            path,
            Value::Double(default_value),
            flags,
            RegisteredPrefType::Other,
        );
    }

    pub fn register_string_pref(&self, path: &str, default_value: &str, flags: u32) {
        self.register(
            path,
            Value::String(default_value.to_string()),
            flags,
            RegisteredPrefType::Other,
        );
    }

    /// `RegisterLanguageTagPref()`: the default is stored as the tag string.
    pub fn register_language_tag_pref(
        &self,
        path: &str,
        default_value: &dyn LanguageTag,
        flags: u32,
    ) {
        self.register(
            path,
            language_tag_to_value(default_value),
            flags,
            RegisteredPrefType::Other,
        );
    }

    /// Stores the path as UTF-8. A path that is not UTF-8 is converted
    /// lossily, where C++ `AsUTF8Unsafe` keeps the bytes.
    pub fn register_file_path_pref(&self, path: &str, default_value: &Path, flags: u32) {
        let text = default_value.to_string_lossy().into_owned();
        self.register(path, Value::String(text), flags, RegisteredPrefType::Other);
    }

    /// Registers a list. The default is an empty list.
    pub fn register_list_pref(&self, path: &str, flags: u32) {
        self.register_list_pref_with_default(path, List::new(), flags);
    }

    pub fn register_list_pref_with_default(&self, path: &str, default_value: List, flags: u32) {
        self.register(
            path,
            Value::List(default_value),
            flags,
            RegisteredPrefType::Other,
        );
    }

    /// Registers a dictionary. The default is an empty dictionary.
    pub fn register_dictionary_pref(&self, path: &str, flags: u32) {
        self.register_dictionary_pref_with_default(path, Dict::new(), flags);
    }

    pub fn register_dictionary_pref_with_default(
        &self,
        path: &str,
        default_value: Dict,
        flags: u32,
    ) {
        self.register(
            path,
            Value::Dict(default_value),
            flags,
            RegisteredPrefType::Other,
        );
    }

    /// Stores the value as a decimal string, with type `Int64`.
    pub fn register_int64_pref(&self, path: &str, default_value: i64, flags: u32) {
        self.register(
            path,
            Value::String(default_value.to_string()),
            flags,
            RegisteredPrefType::Int64,
        );
    }

    /// Stores the value as a decimal string.
    pub fn register_uint64_pref(&self, path: &str, default_value: u64, flags: u32) {
        self.register(
            path,
            Value::String(default_value.to_string()),
            flags,
            RegisteredPrefType::Other,
        );
    }

    /// Stores the time as microseconds since the Windows epoch, in a decimal
    /// string, with type `Time`.
    pub fn register_time_pref(&self, path: &str, default_value: Time, flags: u32) {
        let micros = default_value.since_origin().in_micros();
        self.register(
            path,
            Value::String(micros.to_string()),
            flags,
            RegisteredPrefType::Time,
        );
    }

    /// Stores the delta as microseconds, as `RegisterInt64Pref`.
    pub fn register_time_delta_pref(&self, path: &str, default_value: TimeDelta, flags: u32) {
        self.register_int64_pref(path, default_value.in_micros(), flags);
    }
}

/// Flags for the registration methods that take none.
pub const DEFAULT_FLAGS: u32 = NO_REGISTRATION_FLAGS;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pref_store::PrefStore;

    #[test]
    fn get_registered_pref_type() {
        let registry = PrefRegistrySimple::new();
        registry.register_string_pref("string_pref", "", DEFAULT_FLAGS);
        registry.register_time_pref("time_pref", Time::default(), DEFAULT_FLAGS);
        assert_eq!(
            Some(RegisteredPrefType::Other),
            registry.registry().get_registered_pref_type("string_pref")
        );
        assert_eq!(
            Some(RegisteredPrefType::Time),
            registry.registry().get_registered_pref_type("time_pref")
        );
        assert_eq!(
            None,
            registry
                .registry()
                .get_registered_pref_type("unregistered_pref")
        );
    }

    #[test]
    fn time_is_stored_as_micros_since_windows_epoch() {
        let registry = PrefRegistrySimple::new();
        registry.register_time_pref("t", Time::UNIX_EPOCH, DEFAULT_FLAGS);
        let stored = registry.registry().defaults().get_value("t");
        assert_eq!(Some(Value::String("11644473600000000".into())), stored);
        assert_eq!(
            Some(RegisteredPrefType::Time),
            registry.registry().get_registered_pref_type("t")
        );
    }

    #[test]
    fn time_delta_is_an_int64_in_micros() {
        let registry = PrefRegistrySimple::new();
        registry.register_time_delta_pref("d", TimeDelta::from_secs(2), DEFAULT_FLAGS);
        assert_eq!(
            Some(Value::String("2000000".into())),
            registry.registry().defaults().get_value("d")
        );
        assert_eq!(
            Some(RegisteredPrefType::Int64),
            registry.registry().get_registered_pref_type("d")
        );
    }

    #[test]
    fn list_and_dictionary_defaults_are_empty() {
        let registry = PrefRegistrySimple::new();
        registry.register_list_pref("l", DEFAULT_FLAGS);
        registry.register_dictionary_pref("d", DEFAULT_FLAGS);
        assert_eq!(
            Some(Value::List(vec![])),
            registry.registry().defaults().get_value("l")
        );
        assert_eq!(
            Some(Value::Dict(Dict::new())),
            registry.registry().defaults().get_value("d")
        );
    }
}
