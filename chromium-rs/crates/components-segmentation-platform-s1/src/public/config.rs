// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/config.h` and `config.cc`.

use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

use chromium_base::time::TimeDelta;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::CustomInput_FillPolicy;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use crate::public::constants::segment_id_to_histogram_variant;
use crate::public::input_delegate::InputDelegate;
use crate::public::model_provider::DefaultModelProvider;

/// `Config`: the finch configuration of the segmentation platform.
#[derive(Default)]
pub struct Config {
    /// Distinguishes the kinds of segmentation usages. Mainly used by the
    /// segment selector to find the discrete mapping and to write results to
    /// prefs.
    pub segmentation_key: String,
    /// The name used for the segmentation key in UMA filters.
    pub segmentation_uma_name: String,
    /// Time to live for a segment selection. The selection cannot change before
    /// this duration.
    pub segment_selection_ttl: TimeDelta,
    /// Time to live for an unknown segment selection. Note that when this is
    /// zero, unknown selections are IGNORED once a valid selection was made in
    /// the past. Only a positive value makes unknown segments an output option
    /// after the other valid segments.
    pub unknown_selection_ttl: TimeDelta,
    /// The segments that are needed to make a selection.
    pub segments: BTreeMap<SegmentId, Box<SegmentMetadata>>,
    /// Runs the models in the background and keeps the results ready.
    pub auto_execute_and_cache: bool,
    /// Input delegates for the fill policies of the model metadata. Two configs
    /// cannot provide a delegate for the same policy.
    pub input_delegates: BTreeMap<CustomInput_FillPolicy, Box<dyn InputDelegate>>,
    /// Whether the segment is a boolean model.
    pub is_boolean_segment: bool,
}

/// `Config::SegmentMetadata`: one segment of a config.
pub struct SegmentMetadata {
    /// The name used for this segment in UMA filters.
    pub uma_name: String,
    /// The default model, or score, used when the server model is unavailable.
    pub default_provider: Option<Box<dyn DefaultModelProvider>>,
}

impl SegmentMetadata {
    /// `Config::SegmentMetadata::SegmentMetadata(uma_name)`.
    pub fn new(uma_name: &str) -> Self {
        SegmentMetadata {
            uma_name: uma_name.to_string(),
            default_provider: None,
        }
    }

    /// `Config::SegmentMetadata::SegmentMetadata(uma_name, default_model)`.
    pub fn with_default_provider(
        uma_name: &str,
        default_model: Option<Box<dyn DefaultModelProvider>>,
    ) -> Self {
        SegmentMetadata {
            uma_name: uma_name.to_string(),
            default_provider: default_model,
        }
    }
}

impl std::fmt::Debug for SegmentMetadata {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SegmentMetadata")
            .field("uma_name", &self.uma_name)
            .field("has_default_provider", &self.default_provider.is_some())
            .finish()
    }
}

/// `Config::SegmentMetadata::operator==`: two segments are equal when their UMA
/// names are equal.
impl PartialEq for SegmentMetadata {
    fn eq(&self, other: &Self) -> bool {
        other.uma_name == self.uma_name
    }
}

impl Config {
    /// `Config::AddSegmentId(segment_id)`.
    pub fn add_segment_id(&mut self, segment_id: SegmentId) {
        self.add_segment_id_with_provider(segment_id, None);
    }

    /// `Config::AddSegmentId(segment_id, default_provider)`. The C++ DCHECKs that
    /// the segment is new. If it is not, the existing segment is kept.
    pub fn add_segment_id_with_provider(
        &mut self,
        segment_id: SegmentId,
        default_provider: Option<Box<dyn DefaultModelProvider>>,
    ) {
        match self.segments.entry(segment_id) {
            Entry::Vacant(entry) => {
                let uma_name = segment_id_to_histogram_variant(segment_id);
                entry.insert(Box::new(SegmentMetadata::with_default_provider(
                    &uma_name,
                    default_provider,
                )));
            }
            Entry::Occupied(_) => {
                debug_assert!(false, "segment added twice");
            }
        }
    }

    /// `Config::GetSegmentationFilterName`: the filter name in the metrics.
    pub fn get_segmentation_filter_name(&self) -> String {
        format!("Segmentation_{}", self.segmentation_uma_name)
    }

    /// `Config::GetSegmentUmaName`: the name of `segment` in the metrics, or
    /// `Other` if the config has no such segment.
    pub fn get_segment_uma_name(&self, segment: SegmentId) -> String {
        match self.segments.get(&segment) {
            Some(metadata) => metadata.uma_name.clone(),
            None => "Other".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_names_come_from_the_segment_id() {
        let mut config = Config {
            segmentation_uma_name: "ChromeUserEngagement".to_string(),
            ..Config::default()
        };
        config.add_segment_id(SegmentId::CHROME_USER_ENGAGEMENT);
        assert_eq!(
            config.get_segment_uma_name(SegmentId::CHROME_USER_ENGAGEMENT),
            "ChromeUserEngagement"
        );
        assert_eq!(
            config.get_segment_uma_name(SegmentId::DATABASE_API_CLIENTS),
            "Other"
        );
        assert_eq!(
            config.get_segmentation_filter_name(),
            "Segmentation_ChromeUserEngagement"
        );
    }

    #[test]
    fn segment_metadata_equality_uses_the_uma_name() {
        assert_eq!(SegmentMetadata::new("A"), SegmentMetadata::new("A"));
        assert_ne!(SegmentMetadata::new("A"), SegmentMetadata::new("B"));
    }
}
