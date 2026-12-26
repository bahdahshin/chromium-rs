// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/segment_info_cache.{h,cc}`.

use std::collections::{BTreeMap, BTreeSet};

use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::ModelSource;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

/// `SegmentInfoCache::SegmentInfoList`: the segment ids found, in order, with
/// their infos. The C++ holds pointers into the cache. These are borrows, so
/// they end before the cache changes.
pub type SegmentInfoList<'a> = Vec<(SegmentId, &'a SegmentInfo)>;

/// Represents a cache layer wrapped over the DB layer that stores used
/// SegmentId and SegmentInfo, in order to decrease the time to read from the DB
/// in consecutive calls.
#[derive(Debug, Default)]
pub struct SegmentInfoCache {
    /// `base::flat_map<std::pair<SegmentId, ModelSource>, SegmentInfo>`.
    segment_info_cache: BTreeMap<(SegmentId, ModelSource), SegmentInfo>,
}

impl SegmentInfoCache {
    /// `SegmentInfoCache::SegmentInfoCache()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SegmentInfoCache::GetSegmentInfo`: `None` if the cache has no entry.
    pub fn get_segment_info(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
    ) -> Option<&SegmentInfo> {
        self.segment_info_cache.get(&(segment_id, model_source))
    }

    /// `SegmentInfoCache::GetSegmentInfoForSegments`. The ids come in sorted
    /// order, as in a `flat_set`. An id that has no entry is left out.
    pub fn get_segment_info_for_segments(
        &self,
        segment_ids: &BTreeSet<SegmentId>,
        model_source: ModelSource,
    ) -> SegmentInfoList<'_> {
        let mut segments_found = Vec::new();
        for &target in segment_ids {
            if let Some(info) = self.segment_info_cache.get(&(target, model_source)) {
                segments_found.push((target, info));
            }
        }
        segments_found
    }

    /// `SegmentInfoCache::GetSegmentInfoForBothModels`: the server model entries
    /// first, then the default model entries.
    pub fn get_segment_info_for_both_models(
        &self,
        segment_ids: &BTreeSet<SegmentId>,
    ) -> SegmentInfoList<'_> {
        let mut segments_found =
            self.get_segment_info_for_segments(segment_ids, ModelSource::SERVER_MODEL_SOURCE);
        segments_found.extend(
            self.get_segment_info_for_segments(segment_ids, ModelSource::DEFAULT_MODEL_SOURCE),
        );
        segments_found
    }

    /// `SegmentInfoCache::UpdateSegmentInfo`. Stores `segment_info` with its
    /// model source set to `model_source`. A `None` removes the entry, and
    /// removing a missing entry does nothing.
    pub fn update_segment_info(
        &mut self,
        segment_id: SegmentId,
        model_source: ModelSource,
        segment_info: Option<SegmentInfo>,
    ) {
        match segment_info {
            Some(mut info) => {
                info.model_source = Some(model_source);
                self.segment_info_cache
                    .insert((segment_id, model_source), info);
            }
            None => {
                self.segment_info_cache.remove(&(segment_id, model_source));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
    const SEGMENT_ID2: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHOPPING_USER;
    const SEGMENT_ID3: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SEARCH_USER;
    const DEFAULT_MODEL_SOURCE: ModelSource = ModelSource::DEFAULT_MODEL_SOURCE;
    const SERVER_MODEL_SOURCE: ModelSource = ModelSource::SERVER_MODEL_SOURCE;
    const UNKNOWN_MODEL_SOURCE: ModelSource = ModelSource::UNKNOWN_MODEL_SOURCE;

    fn create_segment(segment_id: SegmentId, model_source: ModelSource) -> SegmentInfo {
        SegmentInfo {
            segment_id: Some(segment_id),
            model_source: Some(model_source),
            ..Default::default()
        }
    }

    fn ids(list: &[SegmentId]) -> BTreeSet<SegmentId> {
        list.iter().copied().collect()
    }

    #[test]
    fn get_segment_info_from_empty_cache() {
        let cache = SegmentInfoCache::new();
        assert!(cache
            .get_segment_info(SEGMENT_ID, SERVER_MODEL_SOURCE)
            .is_none());
        assert!(cache
            .get_segment_info(SEGMENT_ID, DEFAULT_MODEL_SOURCE)
            .is_none());
    }

    #[test]
    fn get_segment_info_from_cache() {
        let mut cache = SegmentInfoCache::new();
        cache.update_segment_info(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE)),
        );
        let info = cache.get_segment_info(SEGMENT_ID, SERVER_MODEL_SOURCE);
        assert_eq!(Some(SEGMENT_ID), info.map(|i| i.segment_id()));
        // Calling GetSegmentInfo again returns the same entry.
        let info = cache.get_segment_info(SEGMENT_ID, SERVER_MODEL_SOURCE);
        assert_eq!(Some(SEGMENT_ID), info.map(|i| i.segment_id()));
        // No default model entry yet.
        assert!(cache
            .get_segment_info(SEGMENT_ID, DEFAULT_MODEL_SOURCE)
            .is_none());

        cache.update_segment_info(
            SEGMENT_ID,
            DEFAULT_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID, DEFAULT_MODEL_SOURCE)),
        );
        let info = cache
            .get_segment_info(SEGMENT_ID, DEFAULT_MODEL_SOURCE)
            .expect("default model entry");
        assert_eq!(SEGMENT_ID, info.segment_id());
        assert_eq!(DEFAULT_MODEL_SOURCE, info.model_source());
    }

    #[test]
    fn get_segment_info_for_segments_from_cache() {
        let mut cache = SegmentInfoCache::new();
        cache.update_segment_info(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE)),
        );
        let found = cache
            .get_segment_info_for_segments(&ids(&[SEGMENT_ID, SEGMENT_ID2]), SERVER_MODEL_SOURCE);
        assert_eq!(1, found.len());
        assert_eq!(SEGMENT_ID, found[0].0);

        cache.update_segment_info(
            SEGMENT_ID2,
            DEFAULT_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID2, DEFAULT_MODEL_SOURCE)),
        );
        let found = cache
            .get_segment_info_for_segments(&ids(&[SEGMENT_ID, SEGMENT_ID2]), SERVER_MODEL_SOURCE);
        assert_eq!(1, found.len());
        assert_eq!(SEGMENT_ID, found[0].0);
        let found = cache
            .get_segment_info_for_segments(&ids(&[SEGMENT_ID, SEGMENT_ID2]), DEFAULT_MODEL_SOURCE);
        assert_eq!(1, found.len());
        assert_eq!(SEGMENT_ID2, found[0].0);

        cache.update_segment_info(
            SEGMENT_ID2,
            SERVER_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID2, SERVER_MODEL_SOURCE)),
        );
        let found = cache
            .get_segment_info_for_segments(&ids(&[SEGMENT_ID, SEGMENT_ID2]), SERVER_MODEL_SOURCE);
        assert_eq!(2, found.len());
        assert_eq!(SEGMENT_ID, found[0].0);
        assert_eq!(SEGMENT_ID2, found[1].0);

        cache.update_segment_info(SEGMENT_ID2, SERVER_MODEL_SOURCE, None);
        let found = cache
            .get_segment_info_for_segments(&ids(&[SEGMENT_ID, SEGMENT_ID2]), SERVER_MODEL_SOURCE);
        assert_eq!(1, found.len());
        assert_eq!(SEGMENT_ID, found[0].0);
    }

    #[test]
    fn get_segment_info_for_both_models_from_cache() {
        let mut cache = SegmentInfoCache::new();
        cache.update_segment_info(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE)),
        );
        let found = cache.get_segment_info_for_both_models(&ids(&[SEGMENT_ID, SEGMENT_ID2]));
        assert_eq!(1, found.len());
        assert_eq!(SEGMENT_ID, found[0].0);

        cache.update_segment_info(
            SEGMENT_ID,
            DEFAULT_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID, DEFAULT_MODEL_SOURCE)),
        );
        let found = cache.get_segment_info_for_both_models(&ids(&[SEGMENT_ID]));
        assert_eq!(2, found.len());
        assert_eq!(SEGMENT_ID, found[0].0);
        assert_eq!(SERVER_MODEL_SOURCE, found[0].1.model_source());
        assert_eq!(SEGMENT_ID, found[1].0);
        assert_eq!(DEFAULT_MODEL_SOURCE, found[1].1.model_source());

        cache.update_segment_info(
            SEGMENT_ID2,
            DEFAULT_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID2, DEFAULT_MODEL_SOURCE)),
        );
        let found = cache.get_segment_info_for_both_models(&ids(&[SEGMENT_ID, SEGMENT_ID2]));
        assert_eq!(3, found.len());
        assert_eq!(SEGMENT_ID, found[0].0);
        assert_eq!(SERVER_MODEL_SOURCE, found[0].1.model_source());
        assert_eq!(SEGMENT_ID, found[1].0);
        assert_eq!(DEFAULT_MODEL_SOURCE, found[1].1.model_source());
        assert_eq!(SEGMENT_ID2, found[2].0);
        assert_eq!(DEFAULT_MODEL_SOURCE, found[2].1.model_source());

        cache.update_segment_info(SEGMENT_ID2, DEFAULT_MODEL_SOURCE, None);
        let found = cache.get_segment_info_for_both_models(&ids(&[SEGMENT_ID, SEGMENT_ID2]));
        assert_eq!(2, found.len());
        assert_eq!(SEGMENT_ID, found[0].0);
        assert_eq!(SERVER_MODEL_SOURCE, found[0].1.model_source());
        assert_eq!(SEGMENT_ID, found[1].0);
        assert_eq!(DEFAULT_MODEL_SOURCE, found[1].1.model_source());

        // A segment id that is not in the cache for either model source.
        let found = cache.get_segment_info_for_both_models(&ids(&[SEGMENT_ID3]));
        assert_eq!(0, found.len());
    }

    #[test]
    fn update_segment_info() {
        let mut cache = SegmentInfoCache::new();
        // Server model.
        let mut created = create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE);
        cache.update_segment_info(SEGMENT_ID, SERVER_MODEL_SOURCE, Some(created.clone()));
        let info = cache
            .get_segment_info(SEGMENT_ID, SERVER_MODEL_SOURCE)
            .unwrap();
        assert_eq!(SEGMENT_ID, info.segment_id());
        assert_eq!(0, info.model_version());

        created.model_version = Some(4);
        cache.update_segment_info(SEGMENT_ID, SERVER_MODEL_SOURCE, Some(created.clone()));
        let info = cache
            .get_segment_info(SEGMENT_ID, SERVER_MODEL_SOURCE)
            .unwrap();
        assert_eq!(SEGMENT_ID, info.segment_id());
        assert_eq!(4, info.model_version());

        // Default model.
        let mut created = create_segment(SEGMENT_ID, DEFAULT_MODEL_SOURCE);
        cache.update_segment_info(SEGMENT_ID, DEFAULT_MODEL_SOURCE, Some(created.clone()));
        let info = cache
            .get_segment_info(SEGMENT_ID, DEFAULT_MODEL_SOURCE)
            .unwrap();
        assert_eq!(SEGMENT_ID, info.segment_id());
        assert_eq!(0, info.model_version());

        created.model_version = Some(7);
        cache.update_segment_info(SEGMENT_ID, DEFAULT_MODEL_SOURCE, Some(created.clone()));
        let info = cache
            .get_segment_info(SEGMENT_ID, DEFAULT_MODEL_SOURCE)
            .unwrap();
        assert_eq!(SEGMENT_ID, info.segment_id());
        assert_eq!(7, info.model_version());

        // Unknown model source: the entry is stored under the given model source.
        let mut created = create_segment(SEGMENT_ID, UNKNOWN_MODEL_SOURCE);
        cache.update_segment_info(SEGMENT_ID, SERVER_MODEL_SOURCE, Some(created.clone()));
        let info = cache
            .get_segment_info(SEGMENT_ID, SERVER_MODEL_SOURCE)
            .unwrap();
        assert_eq!(SEGMENT_ID, info.segment_id());
        assert_eq!(0, info.model_version());
        assert_eq!(SERVER_MODEL_SOURCE, info.model_source());

        created.model_version = Some(2);
        cache.update_segment_info(SEGMENT_ID, SERVER_MODEL_SOURCE, Some(created.clone()));
        let info = cache
            .get_segment_info(SEGMENT_ID, SERVER_MODEL_SOURCE)
            .unwrap();
        assert_eq!(SEGMENT_ID, info.segment_id());
        assert_eq!(2, info.model_version());

        // Deleting a non existing entry.
        cache.update_segment_info(SEGMENT_ID3, SERVER_MODEL_SOURCE, None);
    }

    #[test]
    fn get_segment_info_for_both_models_with_empty_database() {
        let cache = SegmentInfoCache::new();
        let found = cache.get_segment_info_for_both_models(&ids(&[SEGMENT_ID, SEGMENT_ID2]));
        assert!(found.is_empty());
    }
}
