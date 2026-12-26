// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/birth_year_offset_state.{h,cc}`.

use crate::metrics_pref_names::prefs;
use chromium_base::token::{Random, SystemRandom};
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

/// Keeps the birth-year noise offset in Local State.
///
/// The C++ class holds a raw pointer to `PrefService`. Here the state borrows
/// it for its lifetime, so the pointer cannot be null.
pub struct BirthYearOffsetState<'a> {
    local_state: &'a PrefService,
    enabled: bool,
}

impl BirthYearOffsetState<'_> {
    /// Default value for the offset pref when no offset has been generated
    /// yet. Must remain outside `[-RANGE, RANGE]`.
    pub const UNSET_VALUE: i32 = 100;

    /// Sentinel value persisted when the offset cannot be safely determined
    /// for the current client ID. Distinct from [`Self::UNSET_VALUE`] so that
    /// older Chrome milestones also fail closed on downgrade without rolling
    /// a new offset, and large enough that `year - (birth_year + offset)`
    /// stays below the minimum eligible age (21) even for bogus historical
    /// birth years while staying well clear of 32-bit integer overflow.
    pub const UNAVAILABLE_VALUE: i32 = 10000;

    /// Inclusive +/- range in years for randomly choosing the birth-year noise
    /// offset.
    pub const RANGE: i32 = 2;

    /// Registers local state prefs used by this class.
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        registry.register_integer_pref(
            prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET,
            Self::UNSET_VALUE,
            NO_REGISTRATION_FLAGS,
        );
    }
}

impl<'a> BirthYearOffsetState<'a> {
    /// `local_state` must outlive the state.
    pub fn new(local_state: &'a PrefService, enabled: bool) -> Self {
        Self {
            local_state,
            enabled,
        }
    }

    fn offset(&self) -> i32 {
        self.local_state
            .get_integer(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET)
    }

    fn set_offset(&self, value: i32) {
        self.local_state
            .set_integer(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET, value);
    }

    /// Ensures the offset pref is populated when demographics are not
    /// suppressed. Leaves both already-persisted offsets and
    /// [`Self::UNAVAILABLE_VALUE`] untouched. Returns true if a new offset was
    /// written.
    pub fn ensure_offset(&self) -> bool {
        if !self.enabled || self.offset() != Self::UNSET_VALUE {
            return false;
        }
        self.set_offset(SystemRandom.int_in(-Self::RANGE, Self::RANGE));
        true
    }

    /// Persists [`Self::UNAVAILABLE_VALUE`] after recovering a client ID from
    /// an external backup that does not carry the Local State offset. Returns
    /// true if the pref was written.
    pub fn on_client_id_backup_recovered(&self) -> bool {
        if !self.enabled {
            return false;
        }
        self.set_offset(Self::UNAVAILABLE_VALUE);
        true
    }

    /// Updates the offset pref after minting a new client ID. When
    /// `clear_suppression` is true (for a brand-new, unlinked client ID),
    /// clears any persisted [`Self::UNAVAILABLE_VALUE`] sentinel before
    /// ensuring an offset is set. Returns true if a new offset was written.
    pub fn on_new_client_id_created(&self, clear_suppression: bool) -> bool {
        if !self.enabled {
            return false;
        }
        if clear_suppression && self.offset() == Self::UNAVAILABLE_VALUE {
            self.local_state
                .clear_pref(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET);
        }
        self.ensure_offset()
    }

    /// Handles a cloned-install reset. Preserves any already-persisted offset
    /// so the new linked client ID uses the same noise offset. If
    /// `had_prior_client_id` is true and no offset was persisted before
    /// cloning, persists [`Self::UNAVAILABLE_VALUE`] so the clone cannot roll
    /// a second offset that differs from the original install.
    pub fn on_metrics_ids_reset(&self, had_prior_client_id: bool) {
        if self.enabled && had_prior_client_id && self.offset() == Self::UNSET_VALUE {
            self.set_offset(Self::UNAVAILABLE_VALUE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::observers::ObserverList;
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// An in-memory user pref store, as the `TestingPrefServiceSimple` of the
    /// C++ tests has. Copied from the test helpers of `components-prefs-s2`,
    /// which are not public.
    #[derive(Default)]
    struct MemoryPrefStore {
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

        fn read_prefs_async(
            &self,
            _error_delegate: Option<
                Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
            >,
        ) {
        }

        fn commit_pending_write(
            &self,
            _reply_callback: Option<Box<dyn FnOnce()>>,
            _synchronous_done_callback: Option<Box<dyn FnOnce()>>,
            _task_queue: &chromium_base::task::TaskQueue,
        ) {
        }

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// The registry that the service takes. It registers the offset pref the
    /// same way [`BirthYearOffsetState::register_prefs`] does, which takes a
    /// [`PrefRegistrySimple`] that the service cannot share.
    fn service_with_registered_prefs() -> (Rc<PrefService>, Rc<MemoryPrefStore>) {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET,
            Value::Int(BirthYearOffsetState::UNSET_VALUE),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let store = Rc::new(MemoryPrefStore::default());
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(store.clone()));
        (factory.create(registry), store)
    }

    fn get_offset(service: &PrefService) -> i32 {
        service.get_integer(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET)
    }

    fn set_offset(service: &PrefService, offset: i32) {
        service.set_integer(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET, offset);
    }

    fn has_offset_path(service: &PrefService) -> bool {
        service.has_pref_path(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET)
    }

    fn in_range(offset: i32) -> bool {
        (-BirthYearOffsetState::RANGE..=BirthYearOffsetState::RANGE).contains(&offset)
    }

    #[test]
    fn register_prefs_defaults_to_unset() {
        let registry = PrefRegistrySimple::new();
        BirthYearOffsetState::register_prefs(&registry);
        assert_eq!(
            registry
                .registry()
                .defaults()
                .get_value(prefs::METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET),
            Some(Value::Int(BirthYearOffsetState::UNSET_VALUE))
        );

        // The service sees the default, and no value is set by a user.
        let (service, _store) = service_with_registered_prefs();
        assert_eq!(get_offset(&service), BirthYearOffsetState::UNSET_VALUE);
        assert!(!has_offset_path(&service));
    }

    #[test]
    fn disabled_state_is_no_op() {
        let (service, _store) = service_with_registered_prefs();
        let state = BirthYearOffsetState::new(&service, false);

        assert!(!state.ensure_offset());
        assert!(!state.on_client_id_backup_recovered());
        assert!(!state.on_new_client_id_created(true));
        state.on_metrics_ids_reset(true);

        assert_eq!(get_offset(&service), BirthYearOffsetState::UNSET_VALUE);
        assert!(!has_offset_path(&service));
    }

    #[test]
    fn ensure_offset_generates_once_and_is_idempotent() {
        let (service, _store) = service_with_registered_prefs();
        let state = BirthYearOffsetState::new(&service, true);

        assert!(state.ensure_offset());
        let offset = get_offset(&service);
        assert!(in_range(offset));

        assert!(!state.ensure_offset());
        assert_eq!(get_offset(&service), offset);
    }

    #[test]
    fn ensure_offset_preserves_unavailable_sentinel() {
        let (service, _store) = service_with_registered_prefs();
        set_offset(&service, BirthYearOffsetState::UNAVAILABLE_VALUE);
        let state = BirthYearOffsetState::new(&service, true);

        assert!(!state.ensure_offset());
        assert_eq!(
            get_offset(&service),
            BirthYearOffsetState::UNAVAILABLE_VALUE
        );
    }

    #[test]
    fn on_client_id_backup_recovered_marks_unavailable() {
        let (service, _store) = service_with_registered_prefs();
        set_offset(&service, 1);
        let state = BirthYearOffsetState::new(&service, true);

        assert!(state.on_client_id_backup_recovered());
        assert_eq!(
            get_offset(&service),
            BirthYearOffsetState::UNAVAILABLE_VALUE
        );
    }

    #[test]
    fn on_new_client_id_created_clears_suppression_when_set() {
        let (service, _store) = service_with_registered_prefs();
        set_offset(&service, BirthYearOffsetState::UNAVAILABLE_VALUE);
        let state = BirthYearOffsetState::new(&service, true);

        assert!(!state.on_new_client_id_created(false));
        assert_eq!(
            get_offset(&service),
            BirthYearOffsetState::UNAVAILABLE_VALUE
        );

        assert!(state.on_new_client_id_created(true));
        let offset = get_offset(&service);
        assert!(in_range(offset));
    }

    #[test]
    fn on_new_client_id_created_preserves_existing_offset() {
        let (service, _store) = service_with_registered_prefs();
        set_offset(&service, -2);
        let state = BirthYearOffsetState::new(&service, true);

        assert!(!state.on_new_client_id_created(true));
        assert_eq!(get_offset(&service), -2);
    }

    #[test]
    fn on_metrics_ids_reset_suppresses_only_unset_with_id() {
        let (service, _store) = service_with_registered_prefs();
        let state = BirthYearOffsetState::new(&service, true);

        // No prior client ID: leave unset.
        state.on_metrics_ids_reset(false);
        assert_eq!(get_offset(&service), BirthYearOffsetState::UNSET_VALUE);

        // Prior client ID with unset offset: mark unavailable.
        state.on_metrics_ids_reset(true);
        assert_eq!(
            get_offset(&service),
            BirthYearOffsetState::UNAVAILABLE_VALUE
        );

        // Prior client ID with valid offset: preserve existing offset.
        set_offset(&service, 2);
        state.on_metrics_ids_reset(true);
        assert_eq!(get_offset(&service), 2);
    }
}
