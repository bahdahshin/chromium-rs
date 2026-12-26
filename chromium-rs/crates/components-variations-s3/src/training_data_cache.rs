// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/data_collection/
//! training_data_cache.{h,cc}`: training inputs that wait in memory for their
//! request, or are read from the segment info database.
//!
//! The C++ holds a raw pointer to `SegmentInfoDatabase`. Here it holds a
//! [`TrainingDataDatabase`], which `SegmentInfoDatabase` implements. The
//! random source for new request IDs is passed in, as `base::RandUint64` is a
//! process-wide generator in C++.

use chromium_base::token::Random;
use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::TrainingData;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::ModelSource;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::public::trigger::TrainingRequestId;
use components_segmentation_platform_s6::segmentation_platform::internal::database::segment_info_database::{
    SegmentInfoDatabase, SegmentInfoProtoDb, SuccessCallback, TrainingDataCallback,
};
use std::collections::BTreeMap;

/// The part of `SegmentInfoDatabase` that the cache uses.
pub trait TrainingDataDatabase {
    /// `SaveTrainingData`.
    fn save_training_data(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        data: &TrainingData,
        callback: SuccessCallback,
    );

    /// `GetTrainingData`.
    fn get_training_data(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        request_id: TrainingRequestId,
        delete_from_db: bool,
        callback: TrainingDataCallback,
    );
}

impl<D: SegmentInfoProtoDb + 'static> TrainingDataDatabase for SegmentInfoDatabase<D> {
    fn save_training_data(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        data: &TrainingData,
        callback: SuccessCallback,
    ) {
        SegmentInfoDatabase::save_training_data(self, segment_id, model_source, data, callback);
    }

    fn get_training_data(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        request_id: TrainingRequestId,
        delete_from_db: bool,
        callback: TrainingDataCallback,
    ) {
        SegmentInfoDatabase::get_training_data(
            self,
            segment_id,
            model_source,
            request_id,
            delete_from_db,
            callback,
        );
    }
}

/// `TrainingDataCache`.
pub struct TrainingDataCache<'a, Db: TrainingDataDatabase + ?Sized> {
    segment_info_database: &'a Db,
    /// Inputs by segment, model source and request ID, in order of request ID.
    cache: BTreeMap<(SegmentId, ModelSource), BTreeMap<TrainingRequestId, TrainingData>>,
}

/// The key of the cache, as `std::pair<SegmentId, ModelSource>` in C++.
fn cache_key(segment_id: SegmentId, model_source: ModelSource) -> (SegmentId, ModelSource) {
    (segment_id, model_source)
}

impl<'a, Db: TrainingDataDatabase + ?Sized> TrainingDataCache<'a, Db> {
    /// `TrainingDataCache(SegmentInfoDatabase*)`.
    pub fn new(segment_info_database: &'a Db) -> Self {
        TrainingDataCache {
            segment_info_database,
            cache: BTreeMap::new(),
        }
    }

    /// `StoreInputs`. The inputs are stored under the request ID of `data`, or,
    /// with `save_to_db`, written to the database, and the callback does
    /// nothing.
    pub fn store_inputs(
        &mut self,
        segment_id: SegmentId,
        model_source: ModelSource,
        data: &TrainingData,
        save_to_db: bool,
    ) {
        if save_to_db {
            // C++ open item: handling for default models, if required.
            self.segment_info_database.save_training_data(
                segment_id,
                model_source,
                data,
                Box::new(|_| {}),
            );
        } else {
            self.cache
                .entry(cache_key(segment_id, model_source))
                .or_default()
                .insert(
                    TrainingRequestId::from_unsafe_value(data.request_id()),
                    data.clone(),
                );
        }
    }

    /// `GetInputsAndDelete`. Gives the inputs of the request to `callback`, and
    /// removes them from the cache. When the cache has no such request, the
    /// database is asked, and deletes the entry.
    pub fn get_inputs_and_delete(
        &mut self,
        segment_id: SegmentId,
        model_source: ModelSource,
        request_id: TrainingRequestId,
        callback: TrainingDataCallback,
    ) {
        let found = self
            .cache
            .get_mut(&cache_key(segment_id, model_source))
            .and_then(|segment_data| segment_data.remove(&request_id));
        match found {
            Some(data) => {
                // The request was found in the cache: return it. The entry of
                // the segment stays, even when it is empty, as in C++.
                callback(Some(data));
            }
            None => {
                self.segment_info_database.get_training_data(
                    segment_id,
                    model_source,
                    request_id,
                    /*delete_from_db=*/ true,
                    callback,
                );
            }
        }
    }

    /// `GetRequestId`. The first request ID of the segment, in the order that
    /// the cache created them. None when there is none.
    pub fn get_request_id(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
    ) -> Option<TrainingRequestId> {
        // C++ open item: a metric to record how many requests there are
        // every time this function is triggered.
        let segment_data = self.cache.get(&cache_key(segment_id, model_source))?;
        segment_data.keys().next().copied()
    }

    /// `GenerateNextId`. A random request ID. The value is taken from the
    /// unsigned random number, as in C++.
    pub fn generate_next_id(&self, random: &dyn Random) -> TrainingRequestId {
        TrainingRequestId::from_unsafe_value(random.next_u64() as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::TrainingData;
    use std::cell::RefCell;
    use std::rc::Rc;

    const SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
    const REQUEST_ID: TrainingRequestId = TrainingRequestId::from_unsafe_value(1);

    /// `test::TestSegmentInfoDatabase`, for the training data: the entries are
    /// kept per segment and model source, and a read may delete one.
    #[derive(Default)]
    struct FakeSegmentInfoDatabase {
        entries: RefCell<Vec<(SegmentId, ModelSource, TrainingData)>>,
    }

    impl TrainingDataDatabase for FakeSegmentInfoDatabase {
        fn save_training_data(
            &self,
            segment_id: SegmentId,
            model_source: ModelSource,
            data: &TrainingData,
            callback: SuccessCallback,
        ) {
            self.entries
                .borrow_mut()
                .push((segment_id, model_source, data.clone()));
            callback(true);
        }

        fn get_training_data(
            &self,
            segment_id: SegmentId,
            model_source: ModelSource,
            request_id: TrainingRequestId,
            delete_from_db: bool,
            callback: TrainingDataCallback,
        ) {
            let mut entries = self.entries.borrow_mut();
            let position = entries.iter().position(|(seg, source, data)| {
                *seg == segment_id
                    && *source == model_source
                    && TrainingRequestId::from_unsafe_value(data.request_id()) == request_id
            });
            let result = match position {
                Some(index) if delete_from_db => Some(entries.remove(index).2),
                Some(index) => Some(entries[index].2.clone()),
                None => None,
            };
            drop(entries);
            callback(result);
        }
    }

    fn training_data(inputs: &[i32]) -> TrainingData {
        let mut data = TrainingData::default();
        for input in inputs {
            data.inputs.push(*input as f32);
        }
        data.request_id = Some(REQUEST_ID.get_unsafe_value());
        data
    }

    /// Runs `get_inputs_and_delete` and returns what the callback received.
    fn get(
        cache: &mut TrainingDataCache<'_, FakeSegmentInfoDatabase>,
        model_source: ModelSource,
    ) -> Option<Option<TrainingData>> {
        let received = Rc::new(RefCell::new(None));
        let sink = received.clone();
        cache.get_inputs_and_delete(
            SEGMENT_ID,
            model_source,
            REQUEST_ID,
            Box::new(move |data| *sink.borrow_mut() = Some(data)),
        );
        let value = received.borrow().clone();
        value
    }

    fn assert_same_inputs(actual: &Option<TrainingData>, expected: &TrainingData) {
        let Some(actual) = actual else {
            panic!("no training data");
        };
        assert_eq!(actual.inputs, expected.inputs);
    }

    #[test]
    fn get_training_data_from_empty_cache() {
        let db = FakeSegmentInfoDatabase::default();
        let mut cache = TrainingDataCache::new(&db);
        // An empty cache returns no result.
        assert_eq!(
            get(&mut cache, ModelSource::DEFAULT_MODEL_SOURCE),
            Some(None)
        );
        assert_eq!(
            get(&mut cache, ModelSource::SERVER_MODEL_SOURCE),
            Some(None)
        );
    }

    #[test]
    fn get_training_data_from_cache() {
        let db = FakeSegmentInfoDatabase::default();
        let mut cache = TrainingDataCache::new(&db);
        let data = training_data(&[1]);
        cache.store_inputs(SEGMENT_ID, ModelSource::SERVER_MODEL_SOURCE, &data, false);

        // The cache has no entry for the default model source.
        assert_eq!(
            get(&mut cache, ModelSource::DEFAULT_MODEL_SOURCE),
            Some(None)
        );
        // The cache returns and deletes the training data.
        let first = get(&mut cache, ModelSource::SERVER_MODEL_SOURCE);
        assert_same_inputs(&first.flatten(), &data);
        // Nothing is left after the request has been deleted.
        assert_eq!(
            get(&mut cache, ModelSource::SERVER_MODEL_SOURCE),
            Some(None)
        );
    }

    #[test]
    fn get_training_data_from_db() {
        let db = FakeSegmentInfoDatabase::default();
        let mut cache = TrainingDataCache::new(&db);
        let data = training_data(&[1]);
        // Store a training data request to the DB.
        db.save_training_data(
            SEGMENT_ID,
            ModelSource::DEFAULT_MODEL_SOURCE,
            &data,
            Box::new(|_| {}),
        );

        // The DB has no entry for the server model source.
        assert_eq!(
            get(&mut cache, ModelSource::SERVER_MODEL_SOURCE),
            Some(None)
        );
        // The DB returns and deletes the training data.
        let first = get(&mut cache, ModelSource::DEFAULT_MODEL_SOURCE);
        assert_same_inputs(&first.flatten(), &data);
        // No result after the request has been deleted.
        assert_eq!(
            get(&mut cache, ModelSource::DEFAULT_MODEL_SOURCE),
            Some(None)
        );
    }

    #[test]
    fn request_ids_are_in_creation_order() {
        let db = FakeSegmentInfoDatabase::default();
        let mut cache = TrainingDataCache::new(&db);
        assert_eq!(
            cache.get_request_id(SEGMENT_ID, ModelSource::SERVER_MODEL_SOURCE),
            None
        );
        let mut second = training_data(&[2]);
        second.request_id = Some(7);
        let first = training_data(&[1]);
        cache.store_inputs(SEGMENT_ID, ModelSource::SERVER_MODEL_SOURCE, &second, false);
        cache.store_inputs(SEGMENT_ID, ModelSource::SERVER_MODEL_SOURCE, &first, false);
        assert_eq!(
            cache.get_request_id(SEGMENT_ID, ModelSource::SERVER_MODEL_SOURCE),
            Some(REQUEST_ID)
        );
    }

    #[test]
    fn store_inputs_to_db_does_not_cache() {
        let db = FakeSegmentInfoDatabase::default();
        let mut cache = TrainingDataCache::new(&db);
        cache.store_inputs(
            SEGMENT_ID,
            ModelSource::SERVER_MODEL_SOURCE,
            &training_data(&[3]),
            true,
        );
        assert_eq!(
            cache.get_request_id(SEGMENT_ID, ModelSource::SERVER_MODEL_SOURCE),
            None
        );
        assert_eq!(db.entries.borrow().len(), 1);
    }
}
