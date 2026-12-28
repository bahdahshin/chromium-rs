// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/tablet_productivity_user_model.h`
//! and `.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    CustomInput_FillPolicy, SegmentationModelMetadata,
};
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use components_segmentation_platform_s1::internal::metadata::metadata_writer::features::{
    CustomInput, DefaultValue, UMAFeature,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    TABLET_PRODUCTIVITY_USER_KEY, TABLET_PRODUCTIVITY_USER_MODEL_LABEL_HIGH,
    TABLET_PRODUCTIVITY_USER_MODEL_LABEL_MEDIUM, TABLET_PRODUCTIVITY_USER_MODEL_LABEL_NONE,
    TABLET_PRODUCTIVITY_USER_UMA_NAME,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request, Response,
};
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_TABLET_PRODUCTIVITY_USER;

/// `kTabletProductivityUserModelVersion`.
const MODEL_VERSION: i64 = 1;
/// `kTabletProductivityUserSegmentId`.
const SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_TABLET_PRODUCTIVITY_USER;
/// `kTabletProductivityUserSignalStorageLength`.
const SIGNAL_STORAGE_LENGTH: i32 = 60;
/// `kTabletProductivityUserMinSignalCollectionLength`.
const MIN_SIGNAL_COLLECTION_LENGTH: i32 = 7;
/// `kDefaultTTLInDays`.
const DEFAULT_TTL_IN_DAYS: i64 = 7;

/// `kDefaultDesktopSiteSetting`: ALLOW.
const DEFAULT_DESKTOP_SITE_SETTING: [i32; 1] = [0];
/// `kWebContentTargetType`.
const WEB_CONTENT_TARGET_TYPE: [i32; 3] = [0, 1, 2];

/// `kTabletProductivityUserUMAFeatures`. The inputs of the model are the three
/// custom inputs, then these features, in this order.
const UMA_FEATURES: [UMAFeature; 7] = [
    UMAFeature::from_value_histogram(
        "Android.MultiInstance.NumActivities",
        60,
        Aggregation::COUNT,
        &[],
    ),
    UMAFeature::from_user_action("Android.MultiWindowMode.MultiInstance.Enter", 60),
    UMAFeature::from_enum_histogram(
        "ContentSettings.RegularProfile.DefaultRequestDesktopSiteSetting",
        60,
        &DEFAULT_DESKTOP_SITE_SETTING,
    ),
    UMAFeature::from_value_histogram(
        "Android.ActivityStop.NumberOfTabsUsed",
        60,
        Aggregation::COUNT,
        &[],
    ),
    UMAFeature::from_value_histogram("TabGroups.UserGroupCount", 60, Aggregation::COUNT, &[]),
    UMAFeature::from_enum_histogram(
        "Android.DragDrop.FromWebContent.TargetType",
        60,
        &WEB_CONTENT_TARGET_TYPE,
    ),
    UMAFeature::from_user_action("MobilePageLoadedWithKeyboard", 60),
];

/// The number of inputs that are custom inputs (RAM, OS version and PPI).
const CUSTOM_INPUT_COUNT: usize = 3;

/// `TabletProductivityUserModel`: predicts the productivity of the user on a
/// tablet, from the device tier and the multi-window and tab usage.
#[derive(Debug, Default)]
pub struct TabletProductivityUserModel;

impl TabletProductivityUserModel {
    /// `TabletProductivityUserModel::TabletProductivityUserModel`.
    pub fn new() -> Self {
        TabletProductivityUserModel
    }

    /// `TabletProductivityUserModel::GetConfig`: the config, or `None` when the
    /// feature flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_TABLET_PRODUCTIVITY_USER) {
            return None;
        }
        let mut config = Config {
            segmentation_key: TABLET_PRODUCTIVITY_USER_KEY.to_string(),
            segmentation_uma_name: TABLET_PRODUCTIVITY_USER_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            SEGMENT_ID,
            Some(Box::new(TabletProductivityUserModel::new())),
        );
        config.auto_execute_and_cache = true;
        config.is_boolean_segment = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for TabletProductivityUserModel {
    fn segment_id(&self) -> SegmentId {
        SEGMENT_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        default_init_and_fetch_model(self, hasher, model_updated_callback);
    }

    /// `TabletProductivityUserModel::ExecuteModelWithInput`.
    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        if inputs.len() != UMA_FEATURES.len() + CUSTOM_INPUT_COUNT {
            task_runner.post(move || callback(&None));
            return;
        }

        // Getting device tier for user's device.
        // The C++ `float device_ram_in_gb = inputs[0] / 1024;` is a float division.
        let device_ram_in_gb = inputs[0] / 1024.0;
        let device_os_version = inputs[1];
        let device_ppi = inputs[2];
        let device_tier_score: i32 =
            if (device_ram_in_gb >= 8.0 && device_os_version >= 10.0 && device_ppi > 370.0)
                || (device_ram_in_gb >= 6.0 && device_os_version >= 11.0 && device_ppi > 370.0)
            {
                3 // High-Tier Device
            } else if (device_ram_in_gb >= 6.0 && (device_os_version < 11.0 || device_ppi <= 370.0))
                || (device_ram_in_gb > 2.0 && device_os_version >= 10.0)
            {
                2 // Medium-Tier Device
            } else if device_ram_in_gb >= 1.0 && device_os_version >= 1.0 {
                1 // Low-Tier Device
            } else {
                0 // None
            };

        let mut count = 0;
        let is_multi_instance = inputs[3] > 1.0 || (device_os_version < 12.0 && inputs[4] >= 1.0);
        count += i32::from(is_multi_instance);
        let desktop_mode_as_default = inputs[5] >= 1.0;
        count += i32::from(desktop_mode_as_default);
        let tab_used = inputs[6] > 4.0 || inputs[7] >= 1.0;
        count += i32::from(tab_used);
        let is_drag_and_drop = inputs[8] >= 1.0;
        count += i32::from(is_drag_and_drop);
        let is_mobile_page_loaded_with_keyboard = inputs[9] >= 1.0;
        count += i32::from(is_mobile_page_loaded_with_keyboard);

        // Logic for segmenting users into different productivity group.
        let score: f32 = if device_tier_score == 3 && count > 1 {
            2.0
        } else if device_tier_score >= 2 && count >= 1 {
            1.0
        } else {
            0.0
        };

        // `ModelProvider::Response(1, score)` is a vector of one value: `score`.
        let response: Response = vec![score];
        task_runner.post(move || callback(&Some(response)));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for TabletProductivityUserModel {
    /// `TabletProductivityUserModel::GetModelConfig`.
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                MIN_SIGNAL_COLLECTION_LENGTH,
                SIGNAL_STORAGE_LENGTH,
            );

            // Adding custom inputs.
            for (fill_policy, name) in [
                (CustomInput_FillPolicy::FILL_DEVICE_RAM_MB, "DeviceRAMInMB"),
                (
                    CustomInput_FillPolicy::FILL_DEVICE_OS_VERSION_NUMBER,
                    "DeviceOSVersionNumber",
                ),
                (CustomInput_FillPolicy::FILL_DEVICE_PPI, "DevicePPI"),
            ] {
                writer.add_custom_input(&CustomInput {
                    tensor_length: 1,
                    fill_policy,
                    default_value: DefaultValue::NotSet,
                    name: Some(name),
                    args: &[],
                });
            }

            // Set features.
            writer.add_uma_features(&UMA_FEATURES, false);

            // Set OutputConfig.
            writer.add_output_config_for_binned_classifier(
                &[
                    (0.0, TABLET_PRODUCTIVITY_USER_MODEL_LABEL_NONE.to_string()),
                    (1.0, TABLET_PRODUCTIVITY_USER_MODEL_LABEL_MEDIUM.to_string()),
                    (2.0, TABLET_PRODUCTIVITY_USER_MODEL_LABEL_HIGH.to_string()),
                ],
                TABLET_PRODUCTIVITY_USER_MODEL_LABEL_NONE.to_string(),
            );
            writer.add_predicted_result_ttl_in_output_config(
                Vec::new(),
                DEFAULT_TTL_IN_DAYS,
                TimeUnit::DAY,
            );
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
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
        expect_init_and_fetch_model(&TabletProductivityUserModel::new());
    }

    #[test]
    fn execute_model_with_input() {
        let model = TabletProductivityUserModel::new();
        let metadata = expect_init_and_fetch_model(&model);
        assert_eq!(execute_with_input(&model, &[]), None);

        let high = TABLET_PRODUCTIVITY_USER_MODEL_LABEL_HIGH;
        let medium = TABLET_PRODUCTIVITY_USER_MODEL_LABEL_MEDIUM;
        let none = TABLET_PRODUCTIVITY_USER_MODEL_LABEL_NONE;

        // High end tablet productivity users.
        let high_inputs: [[f32; 10]; 4] = [
            [8192.0, 10.0, 371.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            [8192.0, 10.0, 371.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0],
            [6144.0, 11.0, 374.0, 0.0, 0.0, 0.0, 5.0, 0.0, 1.0, 0.0],
            [6144.0, 12.0, 374.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
        ];
        for input in &high_inputs {
            expect_classifier_results(&model, &metadata, input, &[high]);
        }

        // Medium end tablet productivity users.
        let medium_inputs: [[f32; 10]; 7] = [
            [8192.0, 11.0, 371.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            [8192.0, 10.0, 371.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            [6144.0, 11.0, 374.0, 0.0, 0.0, 0.0, 5.0, 0.0, 0.0, 0.0],
            [6144.0, 12.0, 374.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            [3072.0, 10.0, 10.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            [6144.0, 10.0, 670.0, 0.0, 0.0, 0.0, 5.0, 0.0, 0.0, 0.0],
            [6144.0, 11.0, 370.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
        ];
        for input in &medium_inputs {
            expect_classifier_results(&model, &metadata, input, &[medium]);
        }

        // All other tablet productivity users.
        let none_inputs: [[f32; 10]; 3] = [
            [2048.0, 9.0, 10.0, 0.0, 0.0, 0.0, 5.0, 0.0, 1.0, 0.0],
            [5120.0, 9.0, 10.0, 2.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0],
            [5120.0, 9.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        ];
        for input in &none_inputs {
            expect_classifier_results(&model, &metadata, input, &[none]);
        }
    }
}
