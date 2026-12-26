// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/selection/segmentation_result_prefs.{h,cc}`.

use chromium_base::time::Time;
use chromium_base::value::Value;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};

use crate::internal::constants::SEGMENTATION_RESULT_PREF;

/// `SelectedSegment`: the selected segment, for reading and writing prefs.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectedSegment {
    /// The segment selection result.
    pub segment_id: SegmentId,
    /// The discrete score of the model execution of `segment_id`. Without a
    /// discrete mapping it is the model score. May be absent in prefs written by
    /// versions older than M107.
    pub rank: Option<f32>,
    /// The time when the segment was selected. Null when unknown.
    pub selection_time: Time,
    /// Whether the segment selection result is in use.
    pub in_use: bool,
}

impl SelectedSegment {
    /// `SelectedSegment(SegmentId, std::optional<float>)`. `in_use` is false and
    /// `selection_time` is null.
    pub fn new(segment_id: SegmentId, rank: Option<f32>) -> Self {
        Self {
            segment_id,
            rank,
            selection_time: Time::default(),
            in_use: false,
        }
    }
}

/// `SegmentationResultPrefs`: stores the result of segmentation in prefs, for a
/// fast lookup. The result has the selected segment, the time it was first
/// selected (for the TTL) and whether clients started to use it.
pub struct SegmentationResultPrefs<'a> {
    prefs: &'a PrefService,
}

impl<'a> SegmentationResultPrefs<'a> {
    /// Makes the result prefs over `pref_service`.
    pub fn new(pref_service: &'a PrefService) -> Self {
        Self {
            prefs: pref_service,
        }
    }

    /// Writes the selected segment to prefs. When `selected_segment` is `None`,
    /// the previous result of `result_key` is deleted.
    pub fn save_segmentation_result_to_pref(
        &self,
        result_key: &str,
        selected_segment: Option<&SelectedSegment>,
    ) {
        ScopedDictPrefUpdate::new(self.prefs, SEGMENTATION_RESULT_PREF).get(|dictionary| {
            let Some(selected_segment) = selected_segment else {
                dictionary.remove(result_key);
                return;
            };
            let mut segmentation_result = chromium_base::value::Dict::new();
            segmentation_result.insert(
                "segment_id".to_owned(),
                Value::Int(selected_segment.segment_id.0),
            );
            if let Some(rank) = selected_segment.rank {
                segmentation_result
                    .insert("segment_rank".to_owned(), Value::Double(f64::from(rank)));
            }
            segmentation_result.insert("in_use".to_owned(), Value::Bool(selected_segment.in_use));
            segmentation_result.insert(
                "selection_time".to_owned(),
                time_to_value(selected_segment.selection_time),
            );
            dictionary.insert(result_key.to_owned(), Value::Dict(segmentation_result));
        });
    }

    /// Reads the selected segment of `result_key` from prefs, if any.
    ///
    /// The C++ code uses `CHECK`s on the value and on the segment ID. A value
    /// that is not a dictionary, or has no `segment_id`, gives `None` here.
    pub fn read_segmentation_result_from_pref(&self, result_key: &str) -> Option<SelectedSegment> {
        let dictionary = self.prefs.get_dict(SEGMENTATION_RESULT_PREF);
        let value = dictionary.get(result_key)?;
        let segmentation_result = value.as_dict()?;

        let segment_id = segmentation_result
            .get("segment_id")
            .and_then(Value::as_int);
        let rank = segmentation_result
            .get("segment_rank")
            .and_then(Value::as_double)
            // The value is a float in the C++ code, so it is narrowed here.
            .map(|rank| rank as f32);
        let in_use = segmentation_result.get("in_use").and_then(Value::as_bool);
        let selection_time = segmentation_result
            .get("selection_time")
            .and_then(value_to_time);

        let mut selected_segment = SelectedSegment::new(SegmentId(segment_id?), rank);
        if let Some(in_use) = in_use {
            selected_segment.in_use = in_use;
        }
        if let Some(selection_time) = selection_time {
            selected_segment.selection_time = selection_time;
        }
        Some(selected_segment)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::observers::ObserverList;
    use chromium_base::time::TimeDelta;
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

    use super::*;

    /// An in-memory user pref store, as the `TestingPrefServiceSimple` of C++.
    /// `components-prefs-s2` keeps its own copy private to its tests.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: RefCell<chromium_base::value::Dict>,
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

        fn get_value(&self, key: &str) -> Option<chromium_base::value::Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> chromium_base::value::Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: chromium_base::value::Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
        }

        fn get_mutable_value(
            &self,
            key: &str,
            visit: &mut dyn FnMut(&mut chromium_base::value::Value),
        ) -> bool {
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

        fn set_value_silently(&self, key: &str, value: chromium_base::value::Value, _flags: u32) {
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

    /// `base::Time::Now()`, which the C++ test uses for the selection time.
    fn real_now() -> Time {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    /// A pref service with the segmentation result dictionary registered.
    fn make_pref_service() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            SEGMENTATION_RESULT_PREF,
            chromium_base::value::Value::Dict(chromium_base::value::Dict::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(registry)
    }

    #[test]
    fn write_result_and_read() {
        let service = make_pref_service();
        let result_prefs = SegmentationResultPrefs::new(&service);
        let result_key = "some_key";

        // Start the test with no result.
        assert!(result_prefs
            .read_segmentation_result_from_pref(result_key)
            .is_none());

        // Save a result, and read it back.
        let segment_id = SegmentId(4);
        let mut selected_segment = SelectedSegment::new(segment_id, None);
        result_prefs.save_segmentation_result_to_pref(result_key, Some(&selected_segment));
        let current_result = result_prefs
            .read_segmentation_result_from_pref(result_key)
            .expect("the result was saved");
        assert_eq!(segment_id, current_result.segment_id);
        assert!(current_result.rank.is_none());
        assert!(!current_result.in_use);
        assert_eq!(Time::default(), current_result.selection_time);

        // Overwrite the result with a new segment.
        selected_segment.segment_id = SegmentId(5);
        selected_segment.in_use = true;
        let now = real_now();
        selected_segment.selection_time = now;
        selected_segment.rank = Some(10.0);
        result_prefs.save_segmentation_result_to_pref(result_key, Some(&selected_segment));
        let current_result = result_prefs
            .read_segmentation_result_from_pref(result_key)
            .expect("the result was saved");
        assert_eq!(selected_segment.segment_id, current_result.segment_id);
        assert_eq!(Some(10.0), current_result.rank);
        assert!(current_result.in_use);
        assert_eq!(now, current_result.selection_time);

        // Another result with a different key does not overwrite the first key.
        let result_key2 = "some_key2";
        selected_segment.segment_id = SegmentId(6);
        selected_segment.rank = Some(20.0);
        result_prefs.save_segmentation_result_to_pref(result_key2, Some(&selected_segment));
        let current_result = result_prefs
            .read_segmentation_result_from_pref(result_key2)
            .expect("the result was saved");
        assert_eq!(selected_segment.segment_id, current_result.segment_id);
        assert_eq!(Some(20.0), current_result.rank);

        let current_result = result_prefs
            .read_segmentation_result_from_pref(result_key)
            .expect("the first result is kept");
        assert_eq!(SegmentId(5), current_result.segment_id);
        assert_eq!(Some(10.0), current_result.rank);

        // Saving no result deletes the current result.
        result_prefs.save_segmentation_result_to_pref(result_key, None);
        assert!(result_prefs
            .read_segmentation_result_from_pref(result_key)
            .is_none());
    }

    #[test]
    fn corrupted_value() {
        let service = make_pref_service();
        let result_prefs = SegmentationResultPrefs::new(&service);
        let result_key = "some_key";
        let selected_segment = SelectedSegment::new(SegmentId(100), Some(1.0));
        result_prefs.save_segmentation_result_to_pref(result_key, Some(&selected_segment));
        let current_result = result_prefs
            .read_segmentation_result_from_pref(result_key)
            .expect("the result was saved");
        assert_eq!(SegmentId(100), current_result.segment_id);
    }
}
