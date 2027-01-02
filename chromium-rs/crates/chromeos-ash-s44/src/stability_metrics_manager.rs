// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/metrics/stability_metrics_manager.{h,cc}`.
//!
//! The C++ singleton is one per process and holds a raw pointer to the local
//! state. Here the instance lives in a thread local, and it holds an `Rc` to the
//! `PrefService`, since the pref service is not `Send`.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s38::arc_metrics_constants::NativeBridgeType;
use chromeos_ash_s38::arc_prefs::STABILITY_METRICS;
use chromeos_ash_s38::uma::uma_histogram_enumeration;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::ValueType;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;

/// Key of the `Arc.State` value in the stability dictionary.
const ARC_ENABLED_STATE_KEY: &str = "enabled_state";
/// Key of the `Arc.NativeBridgeType` value in the stability dictionary.
const ARC_NATIVE_BRIDGE_TYPE_KEY: &str = "native_bridge_type";

thread_local! {
    static INSTANCE: RefCell<Option<Rc<StabilityMetricsManager>>> = const { RefCell::new(None) };
}

/// `arc::StabilityMetricsManager`. Keeps track of ARC-related stability metrics.
/// In case of a crash, stability metrics from previous session are included in
/// initial stability log, which is generated early on browser startup when ARC
/// services aren't available. This class supports recording stability metrics by
/// persisting them into local state.
pub struct StabilityMetricsManager {
    local_state: Rc<PrefService>,
}

impl StabilityMetricsManager {
    /// `StabilityMetricsManager::Initialize`. Creates the instance of this
    /// thread. It must not exist already.
    pub fn initialize(local_state: Rc<PrefService>) {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            debug_assert!(instance.is_none());
            *instance = Some(Rc::new(Self { local_state }));
        });
    }

    /// `StabilityMetricsManager::Shutdown`. Removes the instance of this thread.
    /// It must exist.
    pub fn shutdown() {
        INSTANCE.with(|instance| {
            let removed = instance.borrow_mut().take();
            debug_assert!(removed.is_some());
        });
    }

    /// `StabilityMetricsManager::Get`. Returns `None` if not initialized, which
    /// happens only in unit tests.
    pub fn get() -> Option<Rc<Self>> {
        INSTANCE.with(|instance| instance.borrow().clone())
    }

    /// Reads metrics from the local state and records them to UMA. Called from
    /// `ChromeOSMetricsProvider` to include stability metrics in all uploaded UMA
    /// logs.
    ///
    /// # Panics
    ///
    /// Panics if the stability metrics preference is not registered as a
    /// dictionary, as the C++ `NOTREACHED` does.
    pub fn record_metrics_to_uma(&self) {
        // The C++ comment says this should never happen, and that the check is
        // kept so that startup does not loop.
        match self.local_state.find_preference(STABILITY_METRICS) {
            Some(pref) if pref.get_type() == ValueType::Dict => {}
            _ => panic!("Local state unavailable, not recording stability metrics."),
        }

        if let Some(enabled_state) = self.get_arc_enabled_state() {
            uma_histogram_enumeration("Arc.State", i64::from(enabled_state));
        }

        if let Some(native_bridge_type) = self.get_arc_native_bridge_type() {
            uma_histogram_enumeration("Arc.NativeBridge", native_bridge_type as i64);
        }
    }

    /// Resets metrics persisted in the local state. Called from `ArcSessionManager`,
    /// which determines whether stability metrics should be recorded for the
    /// current session.
    pub fn reset_metrics(&self) {
        self.local_state.set_dict(STABILITY_METRICS, Dict::new());
    }

    /// Returns the current persisted value, if any, for the `Arc.State` UMA
    /// histogram.
    pub fn get_arc_enabled_state(&self) -> Option<bool> {
        let dict = self.local_state.get_dict(STABILITY_METRICS);
        dict.get(ARC_ENABLED_STATE_KEY).and_then(Value::as_bool)
    }

    /// Sets the value for the `Arc.State` UMA histogram.
    pub fn set_arc_enabled_state(&self, enabled: bool) {
        let mut update = ScopedDictPrefUpdate::new(&self.local_state, STABILITY_METRICS);
        update.get(|dict| {
            dict.insert(ARC_ENABLED_STATE_KEY.to_owned(), Value::Bool(enabled));
        });
    }

    /// Returns the current persisted value, if any, for the `Arc.NativeBridgeType`
    /// UMA histogram.
    pub fn get_arc_native_bridge_type(&self) -> Option<NativeBridgeType> {
        let dict = self.local_state.get_dict(STABILITY_METRICS);
        let value = dict.get(ARC_NATIVE_BRIDGE_TYPE_KEY)?.as_int()?;
        Some(native_bridge_type_from_int(value))
    }

    /// Sets the value for the `Arc.NativeBridgeType` UMA histogram.
    pub fn set_arc_native_bridge_type(&self, native_bridge_type: NativeBridgeType) {
        let mut update = ScopedDictPrefUpdate::new(&self.local_state, STABILITY_METRICS);
        update.get(|dict| {
            dict.insert(
                ARC_NATIVE_BRIDGE_TYPE_KEY.to_owned(),
                Value::Int(native_bridge_type as i32),
            );
        });
    }
}

/// `static_cast<NativeBridgeType>(int)`. A number that is not one of the
/// enumerators is kept as the unknown type, as the C++ enum value would be.
fn native_bridge_type_from_int(value: i32) -> NativeBridgeType {
    match value {
        0 => NativeBridgeType::Unknown,
        1 => NativeBridgeType::None,
        2 => NativeBridgeType::Houdini,
        3 => NativeBridgeType::NdkTranslation,
        _ => NativeBridgeType::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s38::uma::histograms;
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A user pref store that is kept in memory and reads without error, as the
    /// `TestingPrefServiceSimple` of the C++ tests does.
    struct MemoryStore {
        values: RefCell<Dict>,
    }

    impl components_prefs_s1::pref_store::PrefStore for MemoryStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            self.values.borrow().get(key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl components_prefs_s1::writeable_pref_store::WriteablePrefStore for MemoryStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
        }

        fn remove_value(&self, key: &str, _flags: u32) {
            self.values.borrow_mut().remove(key);
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match self.values.borrow_mut().get_mut(key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            self.values.borrow_mut().insert(key.to_owned(), value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for MemoryStore {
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

    /// Initializes the manager with a local state in which the stability
    /// metrics are registered. `StabilityMetricsManagerTest`.
    fn initialize_manager() {
        // The stability dictionary is registered as `RegisterLocalStatePrefs` does.
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            STABILITY_METRICS,
            Value::Dict(Dict::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let store: Rc<dyn PersistentPrefStore> = Rc::new(MemoryStore {
            values: RefCell::new(Dict::new()),
        });
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(store));
        let local_state = factory.create(registry);
        StabilityMetricsManager::initialize(local_state);
    }

    fn manager() -> Rc<StabilityMetricsManager> {
        StabilityMetricsManager::get().expect("initialized by the fixture")
    }

    /// `StabilityMetricsManagerTest`: the fixture initializes the manager before
    /// each test and shuts it down after it.
    fn with_fixture(test: impl FnOnce()) {
        initialize_manager();
        test();
        StabilityMetricsManager::shutdown();
    }

    #[test]
    fn get_arc_enabled_state() {
        with_fixture(|| {
            assert_eq!(manager().get_arc_enabled_state(), None);
            manager().set_arc_enabled_state(true);
            assert_eq!(manager().get_arc_enabled_state(), Some(true));
            manager().set_arc_enabled_state(false);
            assert_eq!(manager().get_arc_enabled_state(), Some(false));
            manager().reset_metrics();
            assert_eq!(manager().get_arc_enabled_state(), None);
        });
    }

    #[test]
    fn get_arc_native_bridge_type() {
        with_fixture(|| {
            assert_eq!(manager().get_arc_native_bridge_type(), None);
            for kind in [
                NativeBridgeType::Unknown,
                NativeBridgeType::None,
                NativeBridgeType::Houdini,
                NativeBridgeType::NdkTranslation,
            ] {
                manager().set_arc_native_bridge_type(kind);
                assert_eq!(manager().get_arc_native_bridge_type(), Some(kind));
            }
            manager().reset_metrics();
            assert_eq!(manager().get_arc_native_bridge_type(), None);
        });
    }

    #[test]
    fn record_enabled_state_to_uma() {
        with_fixture(|| {
            let before_true = histograms().count("Arc.State", 1);
            let before_false = histograms().count("Arc.State", 0);
            manager().set_arc_enabled_state(true);
            manager().record_metrics_to_uma();
            assert_eq!(histograms().count("Arc.State", 1), before_true + 1);
            manager().set_arc_enabled_state(false);
            manager().record_metrics_to_uma();
            assert_eq!(histograms().count("Arc.State", 0), before_false + 1);
        });
    }

    #[test]
    fn record_native_bridge_type_to_uma() {
        with_fixture(|| {
            assert_eq!(
                NativeBridgeType::MAX_VALUE,
                NativeBridgeType::NdkTranslation
            );
            for kind in [
                NativeBridgeType::Unknown,
                NativeBridgeType::None,
                NativeBridgeType::Houdini,
                NativeBridgeType::NdkTranslation,
            ] {
                let before = histograms().count("Arc.NativeBridge", kind as i64);
                manager().set_arc_native_bridge_type(kind);
                manager().record_metrics_to_uma();
                assert_eq!(
                    histograms().count("Arc.NativeBridge", kind as i64),
                    before + 1
                );
            }
        });
    }

    #[test]
    fn reset_metrics() {
        with_fixture(|| {
            let before_state = histograms().count("Arc.State", 1);
            let before_bridge =
                histograms().count("Arc.NativeBridge", NativeBridgeType::None as i64);
            manager().set_arc_enabled_state(true);
            manager().set_arc_native_bridge_type(NativeBridgeType::None);
            manager().record_metrics_to_uma();
            assert_eq!(histograms().count("Arc.State", 1), before_state + 1);
            assert_eq!(
                histograms().count("Arc.NativeBridge", NativeBridgeType::None as i64),
                before_bridge + 1
            );
            manager().reset_metrics();
            manager().record_metrics_to_uma();
            // Bucket counts should remain the same.
            assert_eq!(histograms().count("Arc.State", 1), before_state + 1);
            assert_eq!(
                histograms().count("Arc.NativeBridge", NativeBridgeType::None as i64),
                before_bridge + 1
            );
        });
    }
}
