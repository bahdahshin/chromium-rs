// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/migration/adaptive_toolbar_migration.{h,cc}`.

use chromium_proto::components::segmentation_platform::internal::proto::client_results::ClientResult;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::{
    OutputConfig, TimeUnit,
};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetadataWriter;
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    ADAPTIVE_TOOLBAR_MODEL_LABEL_ADD_TO_BOOKMARKS, ADAPTIVE_TOOLBAR_MODEL_LABEL_NEW_TAB,
    ADAPTIVE_TOOLBAR_MODEL_LABEL_SHARE, ADAPTIVE_TOOLBAR_MODEL_LABEL_TRANSLATE,
    ADAPTIVE_TOOLBAR_MODEL_LABEL_VOICE,
};
use components_segmentation_platform_s2::internal::selection::segmentation_result_prefs::SelectedSegment;

use super::result_migration_utils::{client_result_from_scores, ttl_in_days, NoMetricNameHasher};

/// The labels of the multi class model, in the order of the scores.
const ADAPTIVE_TOOLBAR_MODEL_LABELS: [&str; 5] = [
    ADAPTIVE_TOOLBAR_MODEL_LABEL_NEW_TAB,
    ADAPTIVE_TOOLBAR_MODEL_LABEL_SHARE,
    ADAPTIVE_TOOLBAR_MODEL_LABEL_VOICE,
    ADAPTIVE_TOOLBAR_MODEL_LABEL_TRANSLATE,
    ADAPTIVE_TOOLBAR_MODEL_LABEL_ADD_TO_BOOKMARKS,
];

/// `CreateOutputConfigForAdaptiveToolbar`.
fn create_output_config_for_adaptive_toolbar(config: &Config) -> OutputConfig {
    debug_assert!(!config.segments.is_empty());
    let mut model_metadata = SegmentationModelMetadata::default();
    let hasher = NoMetricNameHasher;
    let mut writer = MetadataWriter::new(&mut model_metadata, &hasher);
    writer.add_output_config_for_multi_class_classifier(
        &ADAPTIVE_TOOLBAR_MODEL_LABELS,
        1,
        Some(1.0),
    );
    writer.add_predicted_result_ttl_in_output_config(
        Vec::new(),
        ttl_in_days(config.segment_selection_ttl),
        TimeUnit::DAY,
    );
    model_metadata.output_config().clone()
}

/// `PopulateModelScoresForAdaptiveToolbar`.
fn populate_model_scores_for_adaptive_toolbar(old_result: &SelectedSegment) -> Vec<f32> {
    let mut model_scores = vec![0.0_f32; 5];
    let segment_id = old_result.segment_id;
    let index = if segment_id == SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB {
        Some(0)
    } else if segment_id == SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE {
        Some(1)
    } else if segment_id == SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_VOICE {
        Some(2)
    } else {
        // Unknown.
        None
    };
    if let Some(slot) = index.and_then(|i| model_scores.get_mut(i)) {
        *slot = 1.0;
    }
    model_scores
}

/// `CreateClientResultForAdaptiveToolbar`.
pub fn create_client_result_for_adaptive_toolbar(
    config: &Config,
    old_result: &SelectedSegment,
) -> ClientResult {
    let output_config = create_output_config_for_adaptive_toolbar(config);
    let model_scores = populate_model_scores_for_adaptive_toolbar(old_result);
    client_result_from_scores(&model_scores, &output_config, old_result.selection_time)
}
