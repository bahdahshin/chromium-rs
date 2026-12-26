// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers: an in-memory user pref store, a pref service on it, and SHA-1
//! for the hashes of the field trials. Not a port of a C++ file.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{
    PersistentPrefStore, PrefReadError, ReadErrorDelegate,
};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};

/// An in-memory user pref store, as the `TestingPrefServiceSimple` of C++.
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

/// A pref service with the preferences that `register` registers, on an
/// in-memory user store.
pub fn make_pref_service(register: impl FnOnce(&PrefRegistry)) -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    register(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

/// Registers a preference with a default value, as `RegisterStringPref` does.
pub fn register_pref(registry: &PrefRegistry, name: &str, default: Value) {
    registry.register_preference(
        name,
        default,
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
}

/// SHA-1 from the reference implementation of `crypto_s1`.
struct ReferenceSha1 {
    data: Vec<u8>,
}

impl HashState for ReferenceSha1 {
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
        Box::new(ReferenceSha1 {
            data: self.data.clone(),
        })
    }
}

/// The primitives of the tests. Only SHA-1 is used by the field trial hashes.
pub struct ReferencePrimitives;

impl ObsoletePrimitives for ReferencePrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 { data: Vec::new() })
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by these tests")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by these tests")
    }
}

/// The test configs and output configs of `migration_test_utils.{h,cc}`. That
/// file is not in a slice, so its helpers are copied here.
pub mod migration_test_utils {
    use chromium_base::time::TimeDelta;
    use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
    use chromium_proto::components::segmentation_platform::public::proto::output_config::{
        OutputConfig, TimeUnit,
    };
    use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
    use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetadataWriter;
    use components_segmentation_platform_s1::public::config::Config;
    use components_segmentation_platform_s1::public::constants::{
        segment_id_to_histogram_variant, ADAPTIVE_TOOLBAR_MODEL_LABEL_ADD_TO_BOOKMARKS,
        ADAPTIVE_TOOLBAR_MODEL_LABEL_NEW_TAB, ADAPTIVE_TOOLBAR_MODEL_LABEL_SHARE,
        ADAPTIVE_TOOLBAR_MODEL_LABEL_TRANSLATE, ADAPTIVE_TOOLBAR_MODEL_LABEL_VOICE,
        ADAPTIVE_TOOLBAR_SEGMENTATION_KEY, ADAPTIVE_TOOLBAR_UMA_NAME,
    };

    use crate::segmentation_platform::internal::migration::result_migration_utils::NoMetricNameHasher;

    const ADAPTIVE_TOOLBAR_MODEL_LABELS: [&str; 5] = [
        ADAPTIVE_TOOLBAR_MODEL_LABEL_NEW_TAB,
        ADAPTIVE_TOOLBAR_MODEL_LABEL_SHARE,
        ADAPTIVE_TOOLBAR_MODEL_LABEL_VOICE,
        ADAPTIVE_TOOLBAR_MODEL_LABEL_TRANSLATE,
        ADAPTIVE_TOOLBAR_MODEL_LABEL_ADD_TO_BOOKMARKS,
    ];

    /// `GetTestConfigForBinaryClassifier`.
    pub fn get_test_config_for_binary_classifier(
        segmentation_key: &str,
        segmentation_uma_name: &str,
        segment_id: SegmentId,
    ) -> Config {
        let mut config = Config {
            segmentation_key: segmentation_key.to_string(),
            segmentation_uma_name: segmentation_uma_name.to_string(),
            segment_selection_ttl: TimeDelta::from_days(7),
            unknown_selection_ttl: TimeDelta::from_days(7),
            is_boolean_segment: true,
            ..Default::default()
        };
        config.add_segment_id(segment_id);
        config
    }

    /// `GetTestConfigForAdaptiveToolbar`.
    pub fn get_test_config_for_adaptive_toolbar() -> Config {
        let mut config = Config {
            segmentation_key: ADAPTIVE_TOOLBAR_SEGMENTATION_KEY.to_string(),
            segmentation_uma_name: ADAPTIVE_TOOLBAR_UMA_NAME.to_string(),
            segment_selection_ttl: TimeDelta::from_days(7),
            ..Default::default()
        };
        config.add_segment_id(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB);
        config.add_segment_id(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE);
        config.add_segment_id(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_VOICE);
        config
    }

    /// `GetTestOutputConfigForBinaryClassifier`.
    pub fn get_test_output_config_for_binary_classifier(segment_id: SegmentId) -> OutputConfig {
        let mut model_metadata = SegmentationModelMetadata::default();
        let hasher = NoMetricNameHasher;
        let mut writer = MetadataWriter::new(&mut model_metadata, &hasher);
        writer.add_output_config_for_binary_classifier(
            0.5,
            &segment_id_to_histogram_variant(segment_id),
            "Other",
        );
        writer.add_predicted_result_ttl_in_output_config(Vec::new(), 7, TimeUnit::DAY);
        model_metadata.output_config().clone()
    }

    /// `GetTestOutputConfigForAdaptiveToolbar`.
    pub fn get_test_output_config_for_adaptive_toolbar() -> OutputConfig {
        let mut model_metadata = SegmentationModelMetadata::default();
        let hasher = NoMetricNameHasher;
        let mut writer = MetadataWriter::new(&mut model_metadata, &hasher);
        writer.add_output_config_for_multi_class_classifier(
            &ADAPTIVE_TOOLBAR_MODEL_LABELS,
            1,
            Some(1.0),
        );
        writer.add_predicted_result_ttl_in_output_config(Vec::new(), 7, TimeUnit::DAY);
        model_metadata.output_config().clone()
    }
}
