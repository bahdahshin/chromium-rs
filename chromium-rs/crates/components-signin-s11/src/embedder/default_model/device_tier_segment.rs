// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/device_tier_segment.{h,cc}`.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    CustomInput_FillPolicy, SegmentationModelMetadata,
};
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use components_segmentation_platform_s1::internal::metadata::metadata_writer::features::{
    CustomInput, DefaultValue, Feature as MetadataFeature,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    FeaturePair, MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    DEVICE_TIER_KEY, DEVICE_TIER_SEGMENT_LABEL_HIGH, DEVICE_TIER_SEGMENT_LABEL_LOW,
    DEVICE_TIER_SEGMENT_LABEL_MEDIUM, DEVICE_TIER_SEGMENT_LABEL_NONE, DEVICE_TIER_UMA_NAME,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request, Response,
};
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_DEVICE_TIER;

/// `kDeviceTierSegmentVersion`.
const DEVICE_TIER_SEGMENT_VERSION: i64 = 1;
/// `kDeviceTierSegmentId`.
const DEVICE_TIER_SEGMENT_ID: SegmentId = SegmentId::DEVICE_TIER_SEGMENT;
/// `kDeviceTierSegmentSignalStorageLength`.
const DEVICE_TIER_SEGMENT_SIGNAL_STORAGE_LENGTH: i32 = 28;
/// `kDeviceTierSegmentMinSignalCollectionLength`.
const DEVICE_TIER_SEGMENT_MIN_SIGNAL_COLLECTION_LENGTH: i32 = 0;

/// `DeviceTierSegment::Label`. The values are the scores of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Label {
    None = 0,
    Low = 1,
    Medium = 2,
    High = 3,
}

/// `DeviceTierSegment::kLabelCount`.
pub const LABEL_COUNT: i32 = 4;

/// `DeviceTierSegment::Feature`: the indices of the inputs of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Feature {
    DeviceRamInMb = 0,
    DeviceOsVersionNumber = 1,
    DevicePpi = 2,
}

/// `DeviceTierSegment::kFeatureCount`.
pub const FEATURE_COUNT: usize = 3;

/// `kDeviceTierSegmentFeatures`.
const DEVICE_TIER_SEGMENT_FEATURES: [FeaturePair<Feature>; FEATURE_COUNT] = [
    (
        Feature::DeviceRamInMb,
        MetadataFeature::Custom(CustomInput {
            tensor_length: 1,
            fill_policy: CustomInput_FillPolicy::FILL_DEVICE_RAM_MB,
            default_value: DefaultValue::NotSet,
            name: Some("DeviceRAMInMB"),
            args: &[],
        }),
    ),
    (
        Feature::DeviceOsVersionNumber,
        MetadataFeature::Custom(CustomInput {
            tensor_length: 1,
            fill_policy: CustomInput_FillPolicy::FILL_DEVICE_OS_VERSION_NUMBER,
            default_value: DefaultValue::NotSet,
            name: Some("DeviceOSVersionNumber"),
            args: &[],
        }),
    ),
    (
        Feature::DevicePpi,
        MetadataFeature::Custom(CustomInput {
            tensor_length: 1,
            fill_policy: CustomInput_FillPolicy::FILL_DEVICE_PPI,
            default_value: DefaultValue::NotSet,
            name: Some("DevicePPI"),
            args: &[],
        }),
    ),
];

/// `DeviceTierSegment`: a default model provider for the device tier segment.
#[derive(Debug, Default)]
pub struct DeviceTierSegment;

impl DeviceTierSegment {
    /// `DeviceTierSegment::DeviceTierSegment`.
    pub fn new() -> Self {
        DeviceTierSegment
    }

    /// `DeviceTierSegment::GetConfig`: the config, or `None` when the feature
    /// flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_DEVICE_TIER) {
            return None;
        }
        let mut config = Config {
            segmentation_key: DEVICE_TIER_KEY.to_string(),
            segmentation_uma_name: DEVICE_TIER_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            DEVICE_TIER_SEGMENT_ID,
            Some(Box::new(DeviceTierSegment::new())),
        );
        config.auto_execute_and_cache = true;
        config.is_boolean_segment = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for DeviceTierSegment {
    fn segment_id(&self) -> SegmentId {
        DEVICE_TIER_SEGMENT_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        default_init_and_fetch_model(self, hasher, model_updated_callback);
    }

    /// `DeviceTierSegment::ExecuteModelWithInput`.
    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        // Invalid inputs.
        if inputs.len() != FEATURE_COUNT {
            task_runner.post(move || callback(&None));
            return;
        }
        // The C++ `inputs[...] / 1024` is a float division.
        let device_ram_in_gb = inputs[Feature::DeviceRamInMb as usize] / 1024.0;
        let device_os_version = inputs[Feature::DeviceOsVersionNumber as usize];
        let device_ppi = inputs[Feature::DevicePpi as usize];
        let score: Label =
            if (device_ram_in_gb >= 8.0 && device_os_version >= 10.0 && device_ppi > 370.0)
                || (device_ram_in_gb >= 6.0 && device_os_version >= 11.0 && device_ppi > 370.0)
            {
                Label::High
            } else if (device_ram_in_gb >= 6.0 && (device_os_version < 11.0 || device_ppi <= 370.0))
                || (device_ram_in_gb > 2.0 && device_os_version >= 10.0)
            {
                Label::Medium
            } else if device_ram_in_gb >= 1.0 && device_os_version >= 1.0 {
                Label::Low
            } else {
                Label::None
            };
        // `ModelProvider::Response(1, score)` is a vector with one value.
        let response: Response = vec![score as i32 as f32];
        task_runner.post(move || callback(&Some(response)));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for DeviceTierSegment {
    /// `DeviceTierSegment::GetModelConfig`.
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                DEVICE_TIER_SEGMENT_MIN_SIGNAL_COLLECTION_LENGTH,
                DEVICE_TIER_SEGMENT_SIGNAL_STORAGE_LENGTH,
            );

            // Set features.
            writer.add_feature_set(&DEVICE_TIER_SEGMENT_FEATURES);

            // Set OutputConfig.
            writer.add_output_config_for_binned_classifier(
                &[
                    (
                        Label::Low as i32 as f32,
                        DEVICE_TIER_SEGMENT_LABEL_LOW.to_string(),
                    ),
                    (
                        Label::Medium as i32 as f32,
                        DEVICE_TIER_SEGMENT_LABEL_MEDIUM.to_string(),
                    ),
                    (
                        Label::High as i32 as f32,
                        DEVICE_TIER_SEGMENT_LABEL_HIGH.to_string(),
                    ),
                ],
                DEVICE_TIER_SEGMENT_LABEL_NONE.to_string(),
            );
            writer.add_predicted_result_ttl_in_output_config(Vec::new(), 7, TimeUnit::DAY);
        }
        Box::new(ModelConfig::new(metadata, DEVICE_TIER_SEGMENT_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        execute_with_input, expect_classifier_results, expect_init_and_fetch_model,
    };

    #[test]
    fn init_and_fetch_model() {
        let _metadata = expect_init_and_fetch_model(&DeviceTierSegment::new());
    }

    #[test]
    fn execute_model_with_input() {
        let model = DeviceTierSegment::new();
        let metadata = expect_init_and_fetch_model(&model);
        assert_eq!(execute_with_input(&model, &[]), None);

        // High-end devices
        let input1 = input(8192.0, 10.0, 371.0);
        expect_classifier_results(
            &model,
            &metadata,
            &input1,
            &[DEVICE_TIER_SEGMENT_LABEL_HIGH],
        );
        let input2 = input(6144.0, 11.0, 374.0);
        expect_classifier_results(
            &model,
            &metadata,
            &input2,
            &[DEVICE_TIER_SEGMENT_LABEL_HIGH],
        );

        // Medium-end devices
        let input3 = input(3072.0, 10.0, 10.0);
        expect_classifier_results(
            &model,
            &metadata,
            &input3,
            &[DEVICE_TIER_SEGMENT_LABEL_MEDIUM],
        );
        let input4 = input(6144.0, 10.0, 670.0);
        expect_classifier_results(
            &model,
            &metadata,
            &input4,
            &[DEVICE_TIER_SEGMENT_LABEL_MEDIUM],
        );
        let input5 = input(6144.0, 11.0, 370.0);
        expect_classifier_results(
            &model,
            &metadata,
            &input5,
            &[DEVICE_TIER_SEGMENT_LABEL_MEDIUM],
        );

        // All other devices
        let input6 = input(2048.0, 9.0, 10.0);
        expect_classifier_results(&model, &metadata, &input6, &[DEVICE_TIER_SEGMENT_LABEL_LOW]);
        let input7 = input(5120.0, 9.0, 10.0);
        expect_classifier_results(&model, &metadata, &input7, &[DEVICE_TIER_SEGMENT_LABEL_LOW]);

        // Not a device.
        expect_classifier_results(
            &model,
            &metadata,
            &[0.0; FEATURE_COUNT],
            &[DEVICE_TIER_SEGMENT_LABEL_NONE],
        );
    }

    /// Builds the inputs in the order of `Feature`.
    fn input(ram_mb: f32, os_version: f32, ppi: f32) -> Vec<f32> {
        let mut inputs = vec![0.0; FEATURE_COUNT];
        inputs[Feature::DeviceRamInMb as usize] = ram_mb;
        inputs[Feature::DeviceOsVersionNumber as usize] = os_version;
        inputs[Feature::DevicePpi as usize] = ppi;
        inputs
    }
}
