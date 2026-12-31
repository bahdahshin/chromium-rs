// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/cached_metrics_provider.{h,cc}`.
//!
//! The C++ class overrides `MetricsProvider::ProvideSystemProfileMetrics`. A
//! Rust trait cannot override a method of its supertrait, so an implementor
//! of `MetricsProvider` calls [`provide_system_profile_metrics`] from its own
//! `provide_system_profile_metrics`.

use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto;
use components_metrics_s4::early_safe_metrics_provider::EarlySafeMetricsProvider;
use components_metrics_s6::early_metrics_guard::EarlyMetricsGuard;

/// The two hooks of `CachedMetricsProvider`.
pub trait CachedMetricsProvider: EarlySafeMetricsProvider {
    /// Called during early startup to populate `system_profile` from the previous
    /// session's cached system profile (`cached_system_profile`). Implementations
    /// MUST NOT perform any blocking operations or IPCs here.
    fn provide_system_profile_metrics_from_cache(
        &mut self,
        cached_system_profile: &SystemProfileProto,
        system_profile: &mut SystemProfileProto,
    );

    /// Called during normal startup/operation (outside `EarlyMetricsGuard`) to
    /// populate `system_profile` with live data. If the live data is not
    /// available yet, implementations must return without writing anything (no
    /// placeholder or default values): this profile is saved to Local State and
    /// becomes the next session's early-startup cache.
    fn provide_system_profile_metrics_normal(&mut self, system_profile: &mut SystemProfileProto);
}

/// `CachedMetricsProvider::ProvideSystemProfileMetrics`.
///
/// While an `EarlyMetricsGuard` is active on this thread, only the cached
/// profile is read, and nothing is written if there is none. Otherwise the
/// normal hook runs.
pub fn provide_system_profile_metrics<P: CachedMetricsProvider + ?Sized>(
    provider: &mut P,
    system_profile: &mut SystemProfileProto,
) {
    if EarlyMetricsGuard::is_early_metrics_recording_active() {
        if let Some(cached) = EarlyMetricsGuard::get_cached_system_profile() {
            provider.provide_system_profile_metrics_from_cache(&cached, system_profile);
        }
        return;
    }

    provider.provide_system_profile_metrics_normal(system_profile);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::observers::ObserverList;
    use chromium_base::task::TaskQueue;
    use chromium_base::value::{Dict, Value};
    use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto;
    use components_metrics_s1::metrics_pref_names::prefs;
    use components_metrics_s1::metrics_provider::MetricsProvider;
    use components_metrics_s4::early_safe_metrics_provider::EarlySafeMetricsProvider;
    use components_metrics_s6::early_metrics_guard::EarlyMetricsGuard;
    use components_metrics_s6::environment_recorder::EnvironmentRecorder;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service::PrefService;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use components_prefs_s2::value_conv::int64_to_value;
    use crypto_obsolete_s1::primitives::ObsoletePrimitives;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};

    use super::{provide_system_profile_metrics, CachedMetricsProvider};

    /// An in-memory user pref store, as `TestingPrefServiceSimple` keeps its
    /// values. The helpers of `components-metrics-s6` are private to that crate.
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

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn commit_pending_write(
            &self,
            _reply_callback: Option<Box<dyn FnOnce()>>,
            _synchronous_done_callback: Option<Box<dyn FnOnce()>>,
            _task_queue: &TaskQueue,
        ) {
        }

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// The SHA-1 of the reference implementation. The MD5 and HMAC-SHA-1
    /// functions are not used by these tests.
    struct ReferencePrimitives;

    /// A SHA-1 that collects its input and computes the digest at the end.
    struct BufferedSha1 {
        data: Vec<u8>,
    }

    impl HashState for BufferedSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.data)
        }

        fn digest_size(&self) -> usize {
            20
        }

        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(BufferedSha1 {
                data: self.data.clone(),
            })
        }
    }

    impl ObsoletePrimitives for ReferencePrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(BufferedSha1 { data: Vec::new() })
        }

        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests")
        }

        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    /// The preferences of `EnvironmentRecorder::register_prefs`, on a
    /// `PrefRegistry`. `PrefRegistrySimple` does not give out its registry
    /// by value, and the service needs one, so the four registrations are
    /// written here as `register_prefs` makes them.
    fn register_recorder_prefs(registry: &PrefRegistry) {
        for path in [
            prefs::STABILITY_SAVED_SYSTEM_PROFILE,
            prefs::STABILITY_SAVED_SYSTEM_PROFILE_HASH,
            prefs::STABILITY_STATS_VERSION,
        ] {
            registry.register_preference(
                path,
                Value::String(String::new()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
        }
        registry.register_preference(
            prefs::STABILITY_STATS_BUILD_TIME,
            int64_to_value(0),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }

    /// A service with the recorder preferences and an in-memory user store.
    fn make_service() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        register_recorder_prefs(&registry);
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(registry)
    }

    /// Records which of the two C++ overrides ran.
    #[derive(Default)]
    struct TestCachedMetricsProvider {
        emitted: bool,
        provided_from_cache: bool,
        provided_normal: bool,
    }

    impl MetricsProvider for TestCachedMetricsProvider {
        fn emitted(&self) -> bool {
            self.emitted
        }

        fn set_emitted(&mut self, emitted: bool) {
            self.emitted = emitted;
        }
    }

    impl EarlySafeMetricsProvider for TestCachedMetricsProvider {}

    impl CachedMetricsProvider for TestCachedMetricsProvider {
        fn provide_system_profile_metrics_from_cache(
            &mut self,
            _cached_system_profile: &SystemProfileProto,
            _system_profile: &mut SystemProfileProto,
        ) {
            self.provided_from_cache = true;
        }

        fn provide_system_profile_metrics_normal(
            &mut self,
            _system_profile: &mut SystemProfileProto,
        ) {
            self.provided_normal = true;
        }
    }

    /// The fixture of the C++ test: a saved system profile in the preferences.
    fn fixture() -> Rc<PrefService> {
        let prefs = make_service();
        let profile = SystemProfileProto {
            client_uuid: Some("test_uuid".to_string()),
            ..Default::default()
        };
        let recorder = EnvironmentRecorder::new(prefs.clone(), Rc::new(ReferencePrimitives));
        recorder.serialize_and_record_environment_to_prefs(&profile);
        prefs
    }

    #[test]
    fn normal_startup() {
        let _prefs = fixture();
        let mut provider = TestCachedMetricsProvider::default();
        let mut system_profile = SystemProfileProto::default();

        // Early guard is NOT active by default.
        assert!(!EarlyMetricsGuard::is_early_metrics_recording_active());

        provide_system_profile_metrics(&mut provider, &mut system_profile);

        // A saved system profile exists, but it must only be read during early
        // startup.
        assert!(!provider.provided_from_cache);
        assert!(provider.provided_normal);
    }

    #[test]
    fn early_startup() {
        let prefs = fixture();
        let mut provider = TestCachedMetricsProvider::default();
        let mut system_profile = SystemProfileProto::default();

        // Simulate early startup.
        let guard = EarlyMetricsGuard::new(Some(prefs.clone()), Rc::new(ReferencePrimitives));
        assert!(EarlyMetricsGuard::is_early_metrics_recording_active());

        provide_system_profile_metrics(&mut provider, &mut system_profile);

        // Early startup is active and local state was provided, so only the
        // cache is read.
        assert!(provider.provided_from_cache);
        assert!(!provider.provided_normal);
        drop(guard);
    }

    #[test]
    fn early_startup_no_local_state() {
        let _prefs = fixture();
        let mut provider = TestCachedMetricsProvider::default();
        let mut system_profile = SystemProfileProto::default();

        let guard = EarlyMetricsGuard::new(None, Rc::new(ReferencePrimitives));

        provide_system_profile_metrics(&mut provider, &mut system_profile);

        // Without local state the cache is not read at all.
        assert!(!provider.provided_from_cache);
        assert!(!provider.provided_normal);
        drop(guard);
    }
}
