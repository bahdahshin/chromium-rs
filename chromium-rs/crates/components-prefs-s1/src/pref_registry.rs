// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `PrefRegistry`, from `components/prefs/pref_registry.h`.

use crate::default_pref_store::DefaultPrefStore;
use crate::pref_store::PrefStore;
use crate::pref_value_map::PrefValueMap;
use crate::{same_type, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// No registration flags.
pub const NO_REGISTRATION_FLAGS: u32 = 0;
/// The pref is "lossy": it may be written to storage later.
pub const LOSSY_PREF: u32 = 1 << 8;
/// Other services may read the pref.
pub const PUBLIC: u32 = 1 << 9;

/// A type that a pref has more specific than its storage `Value` type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisteredPrefType {
    /// Prefs that are not one of the types below.
    Other,
    Int64,
    Time,
}

/// Called after each preference is registered. This replaces the virtual
/// `PrefRegistry::OnPrefRegistered`, which subclasses override in C++.
pub trait PrefRegistrationHook {
    fn on_pref_registered(&self, path: &str, flags: u32);
}

/// Registered preferences, with their default values, flags and types.
pub struct PrefRegistry {
    defaults: Rc<DefaultPrefStore>,
    registration_flags: RefCell<HashMap<String, u32>>,
    /// Shared between regular and incognito registries in C++. Only values
    /// other than `Other` are stored.
    registration_types: Rc<RefCell<HashMap<String, RegisteredPrefType>>>,
    hook: RefCell<Option<Rc<dyn PrefRegistrationHook>>>,
}

impl Default for PrefRegistry {
    fn default() -> Self {
        Self {
            defaults: Rc::new(DefaultPrefStore::new()),
            registration_flags: RefCell::default(),
            registration_types: Rc::new(RefCell::default()),
            hook: RefCell::default(),
        }
    }
}

impl PrefRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the hook that runs after each registration, replacing any earlier one.
    pub fn set_registration_hook(&self, hook: Rc<dyn PrefRegistrationHook>) {
        *self.hook.borrow_mut() = Some(hook);
    }

    /// The registration flags of `pref_name`, or `NO_REGISTRATION_FLAGS`.
    pub fn get_registration_flags(&self, pref_name: &str) -> u32 {
        self.registration_flags
            .borrow()
            .get(pref_name)
            .copied()
            .unwrap_or(NO_REGISTRATION_FLAGS)
    }

    /// The registered type of `pref_name`, or `None` if it is not registered.
    pub fn get_registered_pref_type(&self, pref_name: &str) -> Option<RegisteredPrefType> {
        if let Some(pref_type) = self.registration_types.borrow().get(pref_name) {
            return Some(*pref_type);
        }
        self.defaults
            .get_value(pref_name)
            .map(|_| RegisteredPrefType::Other)
    }

    /// The registered defaults, shared.
    pub fn defaults(&self) -> Rc<DefaultPrefStore> {
        self.defaults.clone()
    }

    /// The defaults store, without taking a share of it.
    pub fn default_store(&self) -> &DefaultPrefStore {
        &self.defaults
    }

    /// A copy of all registered defaults, in key order.
    pub fn default_values(&self) -> PrefValueMap {
        self.defaults.values()
    }

    /// Changes the default value of a registered pref. The pref must have
    /// been registered, with a value of the same type.
    pub fn set_default_pref_value(&self, pref_name: &str, value: Value) {
        let current = self.defaults.get_value(pref_name);
        debug_assert!(
            current.is_some(),
            "Setting default for unregistered pref: {pref_name}"
        );
        debug_assert!(
            current.as_ref().is_some_and(|c| same_type(c, &value)),
            "Wrong type for new default: {pref_name}"
        );
        self.defaults.replace_default_value(pref_name, value);
    }

    /// Registers `path` with a default value, flags and type. Subclasses in
    /// C++ call this.
    pub fn register_preference(
        &self,
        path: &str,
        default_value: Value,
        flags: u32,
        pref_type: RegisteredPrefType,
    ) {
        debug_assert!(
            !matches!(default_value, Value::Null),
            "invalid preference type for {path}"
        );
        debug_assert!(
            self.defaults.get_value(path).is_none(),
            "Trying to register a previously registered pref: {path}"
        );
        debug_assert!(
            !self.registration_flags.borrow().contains_key(path),
            "Trying to register a previously registered pref: {path}"
        );
        // The types are not checked: they are shared with incognito
        // registries, which may write them again.
        self.defaults.set_default_value(path, default_value);
        if flags != NO_REGISTRATION_FLAGS {
            self.registration_flags
                .borrow_mut()
                .insert(path.to_string(), flags);
        }
        // Only types other than `Other` are stored.
        if pref_type != RegisteredPrefType::Other {
            self.registration_types
                .borrow_mut()
                .insert(path.to_string(), pref_type);
        }
        let hook = self.hook.borrow().clone();
        if let Some(hook) = hook {
            hook.on_pref_registered(path, flags);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registering_records_default_flags_and_type() {
        let registry = PrefRegistry::new();
        registry.register_preference(
            "a",
            Value::Bool(true),
            LOSSY_PREF,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            "t",
            Value::String("0".into()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Time,
        );
        assert_eq!(LOSSY_PREF, registry.get_registration_flags("a"));
        assert_eq!(NO_REGISTRATION_FLAGS, registry.get_registration_flags("t"));
        assert_eq!(
            Some(RegisteredPrefType::Other),
            registry.get_registered_pref_type("a")
        );
        assert_eq!(
            Some(RegisteredPrefType::Time),
            registry.get_registered_pref_type("t")
        );
        assert_eq!(None, registry.get_registered_pref_type("missing"));
    }

    #[test]
    fn default_can_be_changed_to_the_same_type() {
        let registry = PrefRegistry::new();
        registry.register_preference(
            "a",
            Value::Int(1),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        registry.set_default_pref_value("a", Value::Int(5));
        assert_eq!(Some(Value::Int(5)), registry.defaults().get_value("a"));
    }

    #[test]
    fn hook_runs_after_registration() {
        struct Recorder(RefCell<Vec<(String, u32)>>);
        impl PrefRegistrationHook for Recorder {
            fn on_pref_registered(&self, path: &str, flags: u32) {
                self.0.borrow_mut().push((path.to_string(), flags));
            }
        }
        let registry = PrefRegistry::new();
        let recorder = Rc::new(Recorder(RefCell::default()));
        registry.set_registration_hook(recorder.clone());
        registry.register_preference("a", Value::Bool(true), PUBLIC, RegisteredPrefType::Other);
        assert_eq!(vec![("a".to_string(), PUBLIC)], *recorder.0.borrow());
    }
}
