// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/migration/binary_classifier_migration.{h,cc}`.

use chromium_proto::components::segmentation_platform::internal::proto::client_results::ClientResult;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::{
    OutputConfig, TimeUnit,
};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetadataWriter;
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s2::internal::selection::segmentation_result_prefs::SelectedSegment;

use super::result_migration_utils::{client_result_from_scores, ttl_in_days, NoMetricNameHasher};

/// `CreateOutputConfigForBinaryClassifier`.
fn create_output_config_for_binary_classifier(config: &Config) -> OutputConfig {
    debug_assert!(config.segments.len() == 1);
    // C++ reads the first segment, which the DCHECK says is the only one.
    let segment_id = config.segments.keys().next().copied().unwrap_or_default();
    let mut model_metadata = SegmentationModelMetadata::default();
    let hasher = NoMetricNameHasher;
    let mut writer = MetadataWriter::new(&mut model_metadata, &hasher);
    writer.add_output_config_for_binary_classifier(
        0.5,
        &config.get_segment_uma_name(segment_id),
        "Other",
    );
    writer.add_predicted_result_ttl_in_output_config(
        Vec::new(),
        ttl_in_days(config.segment_selection_ttl),
        TimeUnit::DAY,
    );
    model_metadata.output_config().clone()
}

/// `PopulateModelScoresForBinaryClassifier`.
fn populate_model_scores_for_binary_classifier(
    config: &Config,
    old_result: &SelectedSegment,
) -> Vec<f32> {
    let first_segment: Option<SegmentId> = config.segments.keys().next().copied();
    let model_score = if first_segment == Some(old_result.segment_id) {
        1.0
    } else {
        0.0
    };
    vec![model_score]
}

/// `CreateClientResultForBinaryClassifier`.
pub fn create_client_result_for_binary_classifier(
    config: &Config,
    old_result: &SelectedSegment,
) -> ClientResult {
    let output_config = create_output_config_for_binary_classifier(config);
    let model_scores = populate_model_scores_for_binary_classifier(config, old_result);
    client_result_from_scores(&model_scores, &output_config, old_result.selection_time)
}
