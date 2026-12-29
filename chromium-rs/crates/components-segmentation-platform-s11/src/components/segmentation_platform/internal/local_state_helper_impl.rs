// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/local_state_helper_impl.h`
//! and `local_state_helper_impl.cc`.
//!
//! The C++ `LocalStateHelper::GetInstance()` returns a process-wide
//! `base::NoDestructor` instance. Here the instance is per thread, and
//! [`LocalStateHelperImpl::instance`] runs a closure with it.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::Time;
use components_prefs_s2::pref_service::PrefService;
use components_segmentation_platform_s2::public::local_state_helper::LocalStateHelper;

/// `LocalStateHelperImpl`: keeps the local state of the browser and reads and
/// writes time prefs in it.
#[derive(Default)]
pub struct LocalStateHelperImpl {
    /// The local state, set by [`LocalStateHelper::initialize`]. `None` before
    /// that.
    local_state: Option<Rc<PrefService>>,
}

thread_local! {
    static INSTANCE: RefCell<LocalStateHelperImpl> =
        RefCell::new(LocalStateHelperImpl::default());
}

impl LocalStateHelperImpl {
    /// `LocalStateHelper::GetInstance()`: runs `f` with the instance of this
    /// thread.
    pub fn instance<R>(f: impl FnOnce(&mut LocalStateHelperImpl) -> R) -> R {
        INSTANCE.with(|instance| f(&mut instance.borrow_mut()))
    }
}

impl LocalStateHelper for LocalStateHelperImpl {
    fn initialize(&mut self, local_state: Rc<PrefService>) {
        self.local_state = Some(local_state);
    }

    fn set_pref_time(&mut self, pref_name: &str, time: Time) {
        if let Some(local_state) = &self.local_state {
            local_state.set_time(pref_name, time);
        }
    }

    fn get_pref_time(&self, pref_name: &str) -> Time {
        match &self.local_state {
            Some(local_state) => local_state.get_time(pref_name),
            None => Time::MAX,
        }
    }

    fn get_local_state_prefs(&self) -> Option<Rc<PrefService>> {
        self.local_state.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::observers::ObserverList;
    use chromium_base::time::TimeDelta;
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    use super::*;

    // A user pref store that keeps its values in memory, as the store of the
    // other test support modules of this slice.
    /// A user pref store that keeps its values in memory. It is always loaded.
    #[derive(Default)]
    pub struct MemoryPrefStore {
        values: RefCell<Dict>,
        observers: ObserverList<dyn PrefStoreObserver>,
    }

    impl PrefStore for MemoryPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }

        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }

        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, key: &str, _flags: u32) {
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }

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

    impl PersistentPrefStore for MemoryPrefStore {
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

    // The embedder registers the prefs that the helper writes.
    fn make_local_state() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        // `RegisterTimePref` with the null time: the time is stored as
        // microseconds since the Windows epoch, in a string.
        for path in ["segmentation.pref", "segmentation.unset"] {
            registry.register_preference(
                path,
                Value::String("0".to_string()),
                0,
                RegisteredPrefType::Time,
            );
        }
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(registry)
    }

    fn time(seconds: i64) -> Time {
        Time::from_origin(TimeDelta::from_secs(seconds))
    }

    #[test]
    fn before_initialize_has_no_local_state() {
        let helper = LocalStateHelperImpl::default();

        assert!(helper.get_local_state_prefs().is_none());
    }

    #[test]
    fn before_initialize_pref_time_is_max() {
        let helper = LocalStateHelperImpl::default();

        assert_eq!(helper.get_pref_time("any.pref"), Time::MAX);
    }

    #[test]
    fn before_initialize_set_pref_time_does_nothing() {
        let mut helper = LocalStateHelperImpl::default();

        helper.set_pref_time("any.pref", time(10));

        assert!(helper.get_local_state_prefs().is_none());
        assert_eq!(helper.get_pref_time("any.pref"), Time::MAX);
    }

    #[test]
    fn initialize_stores_local_state() {
        let local_state = make_local_state();
        let mut helper = LocalStateHelperImpl::default();

        helper.initialize(local_state.clone());

        let stored = helper.get_local_state_prefs().expect("initialized");
        assert!(Rc::ptr_eq(&stored, &local_state));
    }

    #[test]
    fn set_pref_time_writes_to_local_state() {
        let local_state = make_local_state();
        let mut helper = LocalStateHelperImpl::default();
        helper.initialize(local_state.clone());

        helper.set_pref_time("segmentation.pref", time(42));

        assert_eq!(local_state.get_time("segmentation.pref"), time(42));
        assert_eq!(helper.get_pref_time("segmentation.pref"), time(42));
    }

    #[test]
    fn get_pref_time_of_unset_pref_is_null_time() {
        let mut helper = LocalStateHelperImpl::default();
        helper.initialize(make_local_state());

        assert_eq!(helper.get_pref_time("segmentation.unset"), Time::default());
    }

    #[test]
    fn initialize_again_replaces_local_state() {
        let first = make_local_state();
        let second = make_local_state();
        let mut helper = LocalStateHelperImpl::default();
        helper.initialize(first.clone());
        helper.set_pref_time("segmentation.pref", time(1));

        helper.initialize(second.clone());

        assert!(Rc::ptr_eq(
            &helper.get_local_state_prefs().expect("initialized"),
            &second
        ));
        assert_eq!(helper.get_pref_time("segmentation.pref"), Time::default());
    }

    #[test]
    fn instance_keeps_its_local_state_between_calls() {
        let local_state = make_local_state();
        LocalStateHelperImpl::instance(|helper| helper.initialize(local_state.clone()));

        let stored = LocalStateHelperImpl::instance(|helper| helper.get_local_state_prefs());

        assert!(Rc::ptr_eq(&stored.expect("initialized"), &local_state));
    }
}
