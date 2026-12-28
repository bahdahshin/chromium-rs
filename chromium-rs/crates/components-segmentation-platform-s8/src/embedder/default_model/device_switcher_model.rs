// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/device_switcher_model.h`
//! and `.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    CustomInput_FillPolicy, InputFeature_FeatureOneof, SegmentationModelMetadata,
    SegmentationModelMetadata_OutputDescription,
};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use components_segmentation_platform_s1::internal::metadata::metadata_writer::features::{
    CustomInput, DefaultValue, Feature as MetadataFeature,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    FeaturePair, LabelPair, MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    DEVICE_SWITCHER_KEY, DEVICE_SWITCHER_UMA_NAME,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request, Response,
};

/// `DeviceSwitcherModel::kAndroidPhoneLabel` and the other label strings.
pub const ANDROID_PHONE_LABEL: &str = "AndroidPhone";
/// `DeviceSwitcherModel::kIosPhoneChromeLabel`.
pub const IOS_PHONE_CHROME_LABEL: &str = "IosPhoneChrome";
/// `DeviceSwitcherModel::kAndroidTabletLabel`.
pub const ANDROID_TABLET_LABEL: &str = "AndroidTablet";
/// `DeviceSwitcherModel::kIosTabletLabel`.
pub const IOS_TABLET_LABEL: &str = "IosTablet";
/// `DeviceSwitcherModel::kDesktopLabel`.
pub const DESKTOP_LABEL: &str = "Desktop";
/// `DeviceSwitcherModel::kOtherLabel`.
pub const OTHER_LABEL: &str = "Other";
/// `DeviceSwitcherModel::kSyncedAndFirstDeviceLabel`.
pub const SYNCED_AND_FIRST_DEVICE_LABEL: &str = "SyncedAndFirstDevice";
/// `DeviceSwitcherModel::kNotSyncedLabel`.
pub const NOT_SYNCED_LABEL: &str = "NotSynced";

/// `DeviceSwitcherModel::Label`: the classes of the model. The value is the
/// index of the class in the response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Label {
    AndroidPhone = 0,
    IosPhoneChrome = 1,
    AndroidTablet = 2,
    IosTablet = 3,
    Desktop = 4,
    Other = 5,
    SyncedAndFirstDevice = 6,
    NotSynced = 7,
}

/// `DeviceSwitcherModel::kLabelCount`.
pub const LABEL_COUNT: usize = 8;

/// `DeviceSwitcherModel::Feature`: the inputs of the model. The value is the
/// index of the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Feature {
    SyncSuccess = 0,
    AndroidPhoneCount = 1,
    AndroidTabletCount = 2,
    IosPhoneCount = 3,
    IosTabletCount = 4,
    LinuxCount = 5,
    MacCount = 6,
    WindowsCount = 7,
    ChromeOsCount = 8,
    OtherCount = 9,
}

/// `DeviceSwitcherModel::kFeatureCount`.
pub const FEATURE_COUNT: usize = 10;

/// `kDeviceSwitcherModelId`.
const DEVICE_SWITCHER_MODEL_ID: SegmentId =
    SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_DEVICE_SWITCHER;
/// `kDeviceSwitcherMinSignalCollectionLength`.
const DEVICE_SWITCHER_MIN_SIGNAL_COLLECTION_LENGTH: i32 = 0;
/// The model version of `GetModelConfig`.
const MODEL_VERSION: i64 = 1;

/// `kDeviceSwitcherLabels`.
const DEVICE_SWITCHER_LABELS: [LabelPair<Label>; LABEL_COUNT] = [
    (Label::AndroidPhone, ANDROID_PHONE_LABEL),
    (Label::IosPhoneChrome, IOS_PHONE_CHROME_LABEL),
    (Label::AndroidTablet, ANDROID_TABLET_LABEL),
    (Label::IosTablet, IOS_TABLET_LABEL),
    (Label::Desktop, DESKTOP_LABEL),
    (Label::Other, OTHER_LABEL),
    (Label::SyncedAndFirstDevice, SYNCED_AND_FIRST_DEVICE_LABEL),
    (Label::NotSynced, NOT_SYNCED_LABEL),
];

/// `kDeviceSwitcherFeatures`.
const DEVICE_SWITCHER_FEATURES: [FeaturePair<Feature>; 1] = [(
    Feature::SyncSuccess,
    MetadataFeature::from_custom_input(CustomInput {
        tensor_length: 10,
        fill_policy: CustomInput_FillPolicy::FILL_SYNC_DEVICE_INFO,
        default_value: DefaultValue::NotSet,
        name: Some("SyncDeviceInfo"),
        args: &[],
    }),
)];

/// `DeviceSwitcherModel`: predicts the type of the other devices of the user,
/// from the devices that are synced.
#[derive(Debug, Default)]
pub struct DeviceSwitcherModel;

impl DeviceSwitcherModel {
    /// `DeviceSwitcherModel::DeviceSwitcherModel`.
    pub fn new() -> Self {
        DeviceSwitcherModel
    }

    /// `DeviceSwitcherModel::GetConfig`: the config, or `None` when the feature
    /// flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_DEVICE_SWITCHER) {
            return None;
        }
        let mut config = Config {
            segmentation_key: DEVICE_SWITCHER_KEY.to_string(),
            segmentation_uma_name: DEVICE_SWITCHER_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            DEVICE_SWITCHER_MODEL_ID,
            Some(Box::new(DeviceSwitcherModel::new())),
        );
        config.is_boolean_segment = false;
        config.auto_execute_and_cache = false;
        Some(Box::new(config))
    }
}

impl ModelProvider for DeviceSwitcherModel {
    fn segment_id(&self) -> SegmentId {
        DEVICE_SWITCHER_MODEL_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        default_init_and_fetch_model(self, hasher, model_updated_callback);
    }

    /// `DeviceSwitcherModel::ExecuteModelWithInput`.
    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        if inputs.len() != FEATURE_COUNT {
            task_runner.post(move || callback(&None));
            return;
        }
        let input = |feature: Feature| inputs[feature as usize];
        let mut result: Response = vec![0.0; LABEL_COUNT];
        if input(Feature::SyncSuccess) != 0.0 {
            result[Label::NotSynced as usize] = 1.0;
        } else {
            let scaled = |value: f32, factor: f64| (f64::from(value) * factor) as f32;
            result[Label::AndroidPhone as usize] = scaled(input(Feature::AndroidPhoneCount), 1.10);
            result[Label::IosPhoneChrome as usize] = scaled(input(Feature::IosPhoneCount), 1.09);
            result[Label::AndroidTablet as usize] =
                scaled(input(Feature::AndroidTabletCount), 1.08);
            result[Label::IosTablet as usize] = scaled(input(Feature::IosTabletCount), 1.07);
            let desktop_sum = input(Feature::LinuxCount)
                + input(Feature::MacCount)
                + input(Feature::WindowsCount)
                + input(Feature::ChromeOsCount);
            result[Label::Desktop as usize] = scaled(desktop_sum, 1.06);
            result[Label::Other as usize] = scaled(input(Feature::OtherCount), 1.05);
            // `int total`: each float is added as a float, then truncated.
            let mut total: i32 = 0;
            for value in &inputs[Feature::AndroidPhoneCount as usize..FEATURE_COUNT] {
                total = (total as f32 + value) as i32;
            }
            result[Label::SyncedAndFirstDevice as usize] = if total == 0 { 1.0 } else { 0.0 };
        }
        task_runner.post(move || callback(&Some(result)));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for DeviceSwitcherModel {
    /// `DeviceSwitcherModel::GetModelConfig`.
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                DEVICE_SWITCHER_MIN_SIGNAL_COLLECTION_LENGTH,
                28,
            );
            writer.add_feature_set(&DEVICE_SWITCHER_FEATURES);
            writer.add_output_config_for_multi_class_classifier_from_label_set(
                &DEVICE_SWITCHER_LABELS,
                Some(0.1),
            );
        }
        metadata.upload_tensors = Some(false);
        metadata.return_type =
            Some(SegmentationModelMetadata_OutputDescription::RETURN_TYPE_MULTISEGMENT);
        // The custom input of the sync devices waits for the device info.
        if let Some(input) = metadata.input_features.first_mut() {
            if let Some(InputFeature_FeatureOneof::CustomInput(custom_input)) = &mut input.Feature {
                custom_input.additional_args.insert(
                    "wait_for_device_info_in_seconds".to_string(),
                    "60".to_string(),
                );
            }
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::test_support::{
        expect_classifier_results, expect_execution_with_input, expect_init_and_fetch_model,
    };

    /// An input with `value` at each of `features`, and zero elsewhere.
    fn input_with(features: &[(Feature, f32)]) -> Vec<f32> {
        let mut input = vec![0.0_f32; FEATURE_COUNT];
        for (feature, value) in features {
            input[*feature as usize] = *value;
        }
        input
    }

    #[test]
    fn init_and_fetch_model() {
        expect_init_and_fetch_model(&DeviceSwitcherModel::new());
    }

    #[test]
    fn execute_model_with_input() {
        let model = DeviceSwitcherModel::new();
        let metadata = expect_init_and_fetch_model(&model);

        // Input vector empty.
        expect_execution_with_input(&model, &[], None);

        // Syncing failed.
        let input = input_with(&[(Feature::SyncSuccess, 1.0)]);
        expect_execution_with_input(
            &model,
            &input,
            Some(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
        );
        expect_classifier_results(&model, &metadata, &input, &[NOT_SYNCED_LABEL]);

        // Android phone switcher.
        let input = input_with(&[(Feature::AndroidPhoneCount, 1.0)]);
        expect_execution_with_input(
            &model,
            &input,
            Some(&[1.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        );
        expect_classifier_results(&model, &metadata, &input, &[ANDROID_PHONE_LABEL]);

        // IOS phone switcher.
        let input = input_with(&[(Feature::IosPhoneCount, 1.0)]);
        expect_execution_with_input(
            &model,
            &input,
            Some(&[0.0, 1.09, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        );
        expect_classifier_results(&model, &metadata, &input, &[IOS_PHONE_CHROME_LABEL]);

        // Android tablet switcher.
        let input = input_with(&[(Feature::AndroidTabletCount, 1.0)]);
        expect_execution_with_input(
            &model,
            &input,
            Some(&[0.0, 0.0, 1.08, 0.0, 0.0, 0.0, 0.0, 0.0]),
        );
        expect_classifier_results(&model, &metadata, &input, &[ANDROID_TABLET_LABEL]);

        // IOS tablet switcher.
        let input = input_with(&[(Feature::IosTabletCount, 1.0)]);
        expect_execution_with_input(
            &model,
            &input,
            Some(&[0.0, 0.0, 0.0, 1.07, 0.0, 0.0, 0.0, 0.0]),
        );
        expect_classifier_results(&model, &metadata, &input, &[IOS_TABLET_LABEL]);

        // Desktop switcher.
        let input = input_with(&[
            (Feature::LinuxCount, 1.0),
            (Feature::MacCount, 1.0),
            (Feature::WindowsCount, 1.0),
            (Feature::ChromeOsCount, 1.0),
        ]);
        expect_execution_with_input(
            &model,
            &input,
            Some(&[0.0, 0.0, 0.0, 0.0, 4.24, 0.0, 0.0, 0.0]),
        );
        expect_classifier_results(&model, &metadata, &input, &[DESKTOP_LABEL]);

        // Other switcher.
        let input = input_with(&[(Feature::OtherCount, 1.0)]);
        expect_execution_with_input(
            &model,
            &input,
            Some(&[0.0, 0.0, 0.0, 0.0, 0.0, 1.05, 0.0, 0.0]),
        );
        expect_classifier_results(&model, &metadata, &input, &[OTHER_LABEL]);

        // Synced, no other device.
        let input = input_with(&[]);
        expect_execution_with_input(
            &model,
            &input,
            Some(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]),
        );
        expect_classifier_results(&model, &metadata, &input, &[SYNCED_AND_FIRST_DEVICE_LABEL]);

        // Multiple labels.
        let input = input_with(&[
            (Feature::AndroidPhoneCount, 4.0),
            (Feature::AndroidTabletCount, 2.0),
            (Feature::IosPhoneCount, 4.0),
            (Feature::IosTabletCount, 2.0),
            (Feature::LinuxCount, 1.0),
            (Feature::OtherCount, 1.0),
        ]);
        expect_execution_with_input(
            &model,
            &input,
            Some(&[4.4, 4.36, 2.16, 2.14, 1.06, 1.05, 0.0, 0.0]),
        );
        expect_classifier_results(
            &model,
            &metadata,
            &input,
            &[
                ANDROID_PHONE_LABEL,
                IOS_PHONE_CHROME_LABEL,
                ANDROID_TABLET_LABEL,
                IOS_TABLET_LABEL,
                DESKTOP_LABEL,
                OTHER_LABEL,
            ],
        );
    }
}
