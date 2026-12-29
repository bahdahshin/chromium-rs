// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/config_holder.{h,cc}`.

use std::collections::{BTreeMap, BTreeSet};

use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s2::internal::config_parser::get_all_segment_ids_from_configs;

use crate::internal::metadata::metadata_utils::config_uses_legacy_output;

/// Holds all Configs active in the service.
pub struct ConfigHolder {
    /// All the active Config(s) in the service. Boxed, as the C++ `unique_ptr`s
    /// are, so that a Config keeps its address.
    #[allow(clippy::vec_box)]
    configs: Vec<Box<Config>>,
    /// All segment IDs needed for all active Config(s).
    all_segment_ids: BTreeSet<SegmentId>,
    /// All segment IDs that doesn't support output config in metadata.
    legacy_output_segment_ids: BTreeSet<SegmentId>,
    /// List of segmentation keys with exactly one segment ID and supports output
    /// config.
    non_legacy_segmentation_keys: BTreeSet<String>,
    /// List of segmentation keys for Config(s) that doesn't support output configs
    /// in metadata.
    legacy_output_segmentation_keys: BTreeSet<String>,
    /// Map from segment ID to the segmentation key that makes use of it.
    segmentation_key_by_segment_id: BTreeMap<SegmentId, String>,
}

impl ConfigHolder {
    /// `ConfigHolder::ConfigHolder`.
    ///
    /// # Panics
    ///
    /// Panics where the C++ `CHECK`s fail: a config that does not use output
    /// configs has more than one segment, or a segment ID is in two
    /// segmentation keys.
    pub fn new(configs: Vec<Box<Config>>) -> Self {
        let all_segment_ids = get_all_segment_ids_from_configs(&configs);
        let mut holder = ConfigHolder {
            configs,
            all_segment_ids,
            legacy_output_segment_ids: BTreeSet::new(),
            non_legacy_segmentation_keys: BTreeSet::new(),
            legacy_output_segmentation_keys: BTreeSet::new(),
            segmentation_key_by_segment_id: BTreeMap::new(),
        };
        for config in &holder.configs {
            if config_uses_legacy_output(config) {
                holder
                    .legacy_output_segmentation_keys
                    .insert(config.segmentation_key.clone());
                for segment_id in config.segments.keys() {
                    holder.legacy_output_segment_ids.insert(*segment_id);
                }
            } else {
                // Non legacy segment IDs must have a 1:1 relationship with segmentation
                // keys. These checks ensure that.
                assert!(
                    config.segments.len() <= 1,
                    "segmentation_key: {} must not have multiple segments.",
                    config.segmentation_key
                );
                for segment_id in config.segments.keys() {
                    assert!(
                        !holder
                            .segmentation_key_by_segment_id
                            .contains_key(segment_id),
                        "segment_id: {:?} was found in two segmentation keys: {} and {}",
                        segment_id,
                        holder
                            .segmentation_key_by_segment_id
                            .get(segment_id)
                            .map_or("", String::as_str),
                        config.segmentation_key
                    );
                    holder
                        .segmentation_key_by_segment_id
                        .insert(*segment_id, config.segmentation_key.clone());
                }
                holder
                    .non_legacy_segmentation_keys
                    .insert(config.segmentation_key.clone());
            }
        }
        holder
    }

    /// `configs()`.
    pub fn configs(&self) -> &[Box<Config>] {
        &self.configs
    }

    /// `all_segment_ids()`.
    pub fn all_segment_ids(&self) -> &BTreeSet<SegmentId> {
        &self.all_segment_ids
    }

    /// `non_legacy_segmentation_keys()`.
    pub fn non_legacy_segmentation_keys(&self) -> &BTreeSet<String> {
        &self.non_legacy_segmentation_keys
    }

    /// `legacy_output_segment_ids()`.
    pub fn legacy_output_segment_ids(&self) -> &BTreeSet<SegmentId> {
        &self.legacy_output_segment_ids
    }

    /// `GetKeyForSegmentId`. Only if the Config supports output configs in
    /// metadata.
    pub fn get_key_for_segment_id(&self, segment_id: SegmentId) -> Option<String> {
        self.segmentation_key_by_segment_id
            .get(&segment_id)
            .cloned()
    }

    /// `GetConfigForSegmentId`.
    pub fn get_config_for_segment_id(&self, segment_id: SegmentId) -> Option<&Config> {
        self.configs
            .iter()
            .find(|config| config.segments.contains_key(&segment_id))
            .map(|config| config.as_ref())
    }

    /// `IsLegacySegmentationKey`. True if the Config is legacy, does not support
    /// output config and uses discrete mapping.
    pub fn is_legacy_segmentation_key(&self, segmentation_key: &str) -> bool {
        self.legacy_output_segmentation_keys
            .contains(segmentation_key)
    }

    /// `GetConfigForSegmentationKey`. Returns the config for the provided
    /// segmentation key, or `None` if not found. The configs are not mutable
    /// here, so the result is a shared reference.
    pub fn get_config_for_segmentation_key(&self, segmentation_key: &str) -> Option<&Config> {
        self.configs
            .iter()
            .find(|config| config.segmentation_key == segmentation_key)
            .map(|config| config.as_ref())
    }
}
