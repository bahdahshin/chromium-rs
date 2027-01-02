// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/contextual_tasks/public/prefs.h` and `.cc`.

use chromium_base::value::Dict;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

/// `SmartTabSharingSettingsValue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SmartTabSharingSettingsValue {
    Enabled = 0,
    Disabled = 1,
}

pub const CONTEXTUAL_TASKS_ONBOARDING_TOOLTIP_DISMISSED_COUNT: &str =
    "contextual_tasks.onboarding_tooltip_dismissed_count";
pub const CONTEXTUAL_TASKS_ASK_G_TOOLTIP_DISMISSED_COUNT: &str =
    "contextual_tasks.ask_g_tooltip_dismissed_count";
pub const CONTEXTUAL_TASKS_SHARE_OPEN_TABS_EVERY_THREAD: &str =
    "contextual_tasks.share_open_tabs_every_thread";
pub const CONTEXTUAL_TASKS_SITE_EXCLUSIONS: &str = "contextual_tasks.site_exclusions";
pub const CONTEXTUAL_TASKS_SMART_TAB_SHARING_SETTINGS: &str =
    "contextual_tasks.smart_tab_sharing_settings";
pub const CONTEXTUAL_TASKS_SESSION_COUNT_POST_ONBOARDING: &str =
    "contextual_tasks.session_count_post_onboarding";

/// Registers profile prefs.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_integer_pref(
        CONTEXTUAL_TASKS_SMART_TAB_SHARING_SETTINGS,
        SmartTabSharingSettingsValue::Enabled as i32,
        0,
    );
}

/// Saves the `site_exclusions` dictionary. Its keys are lowercase domain names
/// and its values are the timestamps in milliseconds since the Unix epoch.
pub fn save_site_exclusions_to_prefs(pref_service: &PrefService, site_exclusions: &Dict) {
    pref_service.set_dict(CONTEXTUAL_TASKS_SITE_EXCLUSIONS, site_exclusions.clone());
}

/// Returns the site exclusions dictionary. The C++ returns a reference into
/// the pref service; this port returns a copy.
pub fn read_site_exclusions_from_prefs(pref_service: &PrefService) -> Dict {
    pref_service.get_dict(CONTEXTUAL_TASKS_SITE_EXCLUSIONS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// An in-memory user store. Observers are not needed by these tests.
    #[derive(Default)]
    struct MemoryUserStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for MemoryUserStore {
        fn add_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}
        fn remove_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}
        fn has_observers(&self) -> bool {
            false
        }
        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }
        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryUserStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
        }
        fn remove_value(&self, key: &str, _flags: u32) {
            remove_by_dotted_path(&mut self.values.borrow_mut(), key);
        }
        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match components_prefs_s1::dotted_path::find_by_dotted_path_mut(
                &mut self.values.borrow_mut(),
                key,
            ) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }
        fn report_value_changed(&self, _key: &str, _flags: u32) {}
        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }
        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for MemoryUserStore {
        fn read_only(&self) -> bool {
            false
        }
        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }
        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }
        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}
        fn schedule_pending_lossy_writes(&self) {}
        fn on_store_deletion_from_disk(&self) {}
        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    #[test]
    fn save_and_read_site_exclusions() {
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryUserStore::default())));
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            CONTEXTUAL_TASKS_SITE_EXCLUSIONS,
            Value::Dict(Dict::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let pref_service = factory.create(registry);

        // Initially empty.
        assert!(read_site_exclusions_from_prefs(&pref_service).is_empty());

        // Milliseconds since the Unix epoch, as in the C++ test.
        let time1: f64 = 1234567890123.0;
        let time2: f64 = 1234560000000.0;

        // Save some exclusions.
        let mut exclusions_to_save = Dict::new();
        exclusions_to_save.insert("example.com".to_string(), Value::Double(time1));
        exclusions_to_save.insert("test.org".to_string(), Value::Double(time2));
        save_site_exclusions_to_prefs(&pref_service, &exclusions_to_save);

        // Read them back.
        let read_exclusions = read_site_exclusions_from_prefs(&pref_service);
        assert_eq!(2, read_exclusions.len());

        let time1_val = read_exclusions.get("example.com");
        assert!(time1_val.is_some());
        assert_eq!(Some(time1), time1_val.and_then(Value::as_double));

        let time2_val = read_exclusions.get("test.org");
        assert!(time2_val.is_some());
        assert_eq!(Some(time2), time2_val.and_then(Value::as_double));
    }
}
