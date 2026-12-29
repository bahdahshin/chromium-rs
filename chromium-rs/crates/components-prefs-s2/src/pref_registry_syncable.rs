// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/pref_registry/pref_registry_syncable.h` and `.cc`.
//!
//! C++ inherits from `PrefRegistrySimple`. Here `PrefRegistrySyncable` holds
//! one and dereferences to it. The `OnPrefRegistered` override is a
//! [`PrefRegistrationHook`] that the registry calls.

use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;

use components_prefs_s1::pref_registry::PrefRegistrationHook;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `PrefRegistrySyncable::SYNCABLE_PREF`: the preference is synced.
pub const SYNCABLE_PREF: u32 = 1 << 0;
/// `PrefRegistrySyncable::SYNCABLE_PRIORITY_PREF`: the preference is synced,
/// is never encrypted, and is synced before other data types.
pub const SYNCABLE_PRIORITY_PREF: u32 = 1 << 1;
/// `PrefRegistrySyncable::SYNCABLE_OS_PREF` (ChromeOS): an OS setting, synced
/// separately from browser prefs.
pub const SYNCABLE_OS_PREF: u32 = 1 << 2;
/// `PrefRegistrySyncable::SYNCABLE_OS_PRIORITY_PREF` (ChromeOS).
pub const SYNCABLE_OS_PRIORITY_PREF: u32 = 1 << 3;
/// `PrefRegistrySyncable::CLEAR_ON_SIGNOUT`: the preference is reset when the
/// primary account is removed or replaced.
pub const CLEAR_ON_SIGNOUT: u32 = 1 << 4;

/// The flags that make a preference syncable (`kSyncablePrefFlags`). The
/// OS flags are included, since the ChromeOS side is ported.
const SYNCABLE_PREF_FLAGS: u32 =
    SYNCABLE_OS_PREF | SYNCABLE_OS_PRIORITY_PREF | SYNCABLE_PREF | SYNCABLE_PRIORITY_PREF;

/// `PrefRegistrySyncable::SyncableRegistrationCallback`: called with the
/// path and the flags of a syncable preference, after it is registered.
pub type SyncableRegistrationCallback = Rc<dyn Fn(&str, u32)>;

/// The `OnPrefRegistered` override of `PrefRegistrySyncable`.
struct SyncableHook {
    callback: Rc<RefCell<Option<SyncableRegistrationCallback>>>,
}

impl PrefRegistrationHook for SyncableHook {
    /// `PrefRegistrySyncable::OnPrefRegistered`.
    ///
    /// # Panics
    ///
    /// Panics if `CLEAR_ON_SIGNOUT` is combined with a sync flag, as the C++
    /// `CHECK` says.
    fn on_pref_registered(&self, path: &str, flags: u32) {
        debug_assert!(
            flags & SYNCABLE_PREF == 0 || flags & SYNCABLE_PRIORITY_PREF == 0,
            "{path}: SYNCABLE_PREF and SYNCABLE_PRIORITY_PREF are exclusive"
        );
        debug_assert!(
            flags & SYNCABLE_OS_PREF == 0 || flags & SYNCABLE_OS_PRIORITY_PREF == 0,
            "{path}: SYNCABLE_OS_PREF and SYNCABLE_OS_PRIORITY_PREF are exclusive"
        );
        assert!(
            flags & CLEAR_ON_SIGNOUT == 0 || flags & SYNCABLE_PREF_FLAGS == 0,
            "{path}: CLEAR_ON_SIGNOUT can't be combined with sync flags."
        );
        if flags & SYNCABLE_PREF_FLAGS != 0 {
            // Clone the callback out, so that it can change the callback.
            let callback = self.callback.borrow().clone();
            if let Some(callback) = callback {
                callback(path, flags);
            }
        }
    }
}

/// `user_prefs::PrefRegistrySyncable`: a registry for syncable preferences.
///
/// It calls its callback when a syncable preference is registered. That lets
/// preferences be registered after the `PrefService` was created, which only
/// tests need.
pub struct PrefRegistrySyncable {
    simple: PrefRegistrySimple,
    callback: Rc<RefCell<Option<SyncableRegistrationCallback>>>,
}

impl Default for PrefRegistrySyncable {
    /// `PrefRegistrySyncable::PrefRegistrySyncable()`.
    fn default() -> Self {
        let callback = Rc::new(RefCell::new(None));
        let simple = PrefRegistrySimple::new();
        simple
            .registry()
            .set_registration_hook(Rc::new(SyncableHook {
                callback: callback.clone(),
            }));
        Self { simple, callback }
    }
}

impl Deref for PrefRegistrySyncable {
    type Target = PrefRegistrySimple;

    fn deref(&self) -> &PrefRegistrySimple {
        &self.simple
    }
}

impl PrefRegistrySyncable {
    /// `PrefRegistrySyncable::SetSyncableRegistrationCallback`. One callback is
    /// kept. A new one replaces the old one.
    pub fn set_syncable_registration_callback(&self, callback: SyncableRegistrationCallback) {
        *self.callback.borrow_mut() = Some(callback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_prefs_s1::pref_registry::{LOSSY_PREF, PUBLIC};
    use std::cell::Cell;

    #[test]
    fn syncable_prefs_call_the_callback_once_each() {
        let registry = PrefRegistrySyncable::default();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        registry.set_syncable_registration_callback(Rc::new(move |path, flags| {
            log.borrow_mut().push((path.to_string(), flags));
        }));
        registry.register_boolean_pref("a", true, SYNCABLE_PREF);
        registry.register_boolean_pref("b", true, 0);
        registry.register_boolean_pref("c", true, SYNCABLE_PRIORITY_PREF);
        assert_eq!(
            vec![
                ("a".to_string(), SYNCABLE_PREF),
                ("c".to_string(), SYNCABLE_PRIORITY_PREF),
            ],
            *seen.borrow()
        );
    }

    #[test]
    fn non_syncable_flags_do_not_call_the_callback() {
        let registry = PrefRegistrySyncable::default();
        let calls = Rc::new(Cell::new(0));
        let count = calls.clone();
        registry.set_syncable_registration_callback(Rc::new(move |_, _| {
            count.set(count.get() + 1);
        }));
        registry.register_boolean_pref("a", true, LOSSY_PREF | PUBLIC | CLEAR_ON_SIGNOUT);
        assert_eq!(0, calls.get());
    }

    #[test]
    fn a_new_callback_replaces_the_old_one() {
        let registry = PrefRegistrySyncable::default();
        let first = Rc::new(Cell::new(0));
        let first_count = first.clone();
        registry.set_syncable_registration_callback(Rc::new(move |_, _| {
            first_count.set(first_count.get() + 1);
        }));
        registry.set_syncable_registration_callback(Rc::new(|_, _| {}));
        registry.register_boolean_pref("a", true, SYNCABLE_PREF);
        assert_eq!(0, first.get());
    }

    #[test]
    #[should_panic(expected = "CLEAR_ON_SIGNOUT")]
    fn clear_on_signout_with_a_sync_flag_panics() {
        let registry = PrefRegistrySyncable::default();
        registry.register_boolean_pref("a", true, CLEAR_ON_SIGNOUT | SYNCABLE_PREF);
    }
}
