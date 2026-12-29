// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/fedcm_user_segment.h`
//! and `fedcm_user_segment.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use components_segmentation_platform_s1::internal::metadata::metadata_writer::features::{
    self, Feature,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    FED_CM_USER_KEY, FED_CM_USER_UMA_NAME,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_FEDCM_USER;

/// `kFedCmUserSegmentId`.
const FED_CM_USER_SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_FEDCM_USER;
/// Store 28 buckets of input data (28 days).
const FED_CM_USER_SIGNAL_STORAGE_LENGTH: i32 = 28;
/// Collect signals immediately.
const FED_CM_USER_MIN_SIGNAL_COLLECTION_LENGTH: i32 = 0;
/// Refresh the result every 7 days.
const FED_CM_USER_RESULT_TTL_DAYS: i64 = 7;
/// The model version of the C++ `ModelConfig`.
const MODEL_VERSION: i64 = 1;

/// Positive enum values for Blink.FedCm.Status.RequestIdToken.
const TOKEN_RESPONSE_POSITIVE_ENUM_VALUES: [i32; 2] = [
    0,  // Success using token in HTTP response.
    46, // Success using identity provider resolve.
];

/// Negative enum values for Blink.FedCm.CancelReason.
const CANCEL_REASON_NEGATIVE_ENUM_VALUES: [i32; 2] = [
    2, // Close button.
    3, // Swipe.
];

/// Enum value for Blink.FedCm.IsSignInUser.
const IS_SIGN_IN_USER_VALUE: [i32; 1] = [
    1, // True.
];

const FED_CM_USER_LOUD_LABEL: &str = "FedCmUserLoud";
const FED_CM_USER_QUIET_LABEL: &str = "FedCmUserQuiet";

/// The input features of the model, in the order of the C++ `Feature` enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum FedCmFeature {
    /// Number of times accounts dialog is shown.
    AccountsDialogShown = 0,
    /// Number of successful token requests.
    RequestIdToken = 1,
    /// Number of times user has intentionally closed FedCM UI (close
    /// button or swipe).
    CancelReason = 2,
    /// Whether the user is signed in, that is used FedCM previously.
    IsSignInUser = 3,
}

impl FedCmFeature {
    /// `kFeatureCount`.
    pub const COUNT: usize = 4;
}

/// `kFedCmUserUMAFeatures`, in the order of [`FedCmFeature`].
const FED_CM_USER_UMA_FEATURES: [Feature; FedCmFeature::COUNT] = [
    // Number of times accounts dialog is shown.
    features::uma_count("Blink.FedCm.AccountsDialogShown", 28),
    // Number of successful token requests.
    features::uma_enum(
        "Blink.FedCm.Status.RequestIdToken",
        28,
        &TOKEN_RESPONSE_POSITIVE_ENUM_VALUES,
    ),
    // Number of times user has intentionally closed FedCM UI.
    features::uma_enum(
        "Blink.FedCm.CancelReason",
        28,
        &CANCEL_REASON_NEGATIVE_ENUM_VALUES,
    ),
    // Whether the user is signed in i.e. used FedCM previously.
    features::uma_enum("Blink.FedCm.IsSignInUser", 28, &IS_SIGN_IN_USER_VALUE),
];

/// `FedCmUserModel`: predicts whether the user is a FedCM user.
#[derive(Debug, Default)]
pub struct FedCmUserModel;

impl FedCmUserModel {
    /// `FedCmUserModel::FedCmUserModel`.
    pub fn new() -> Self {
        FedCmUserModel
    }

    /// `FedCmUserModel::GetConfig`: the config, or `None` when the feature
    /// flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_FEDCM_USER) {
            return None;
        }
        let mut config = Config {
            segmentation_key: FED_CM_USER_KEY.to_string(),
            segmentation_uma_name: FED_CM_USER_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            FED_CM_USER_SEGMENT_ID,
            Some(Box::new(FedCmUserModel::new())),
        );
        config.auto_execute_and_cache = false;
        config.is_boolean_segment = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for FedCmUserModel {
    fn segment_id(&self) -> SegmentId {
        FED_CM_USER_SEGMENT_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        default_init_and_fetch_model(self, hasher, model_updated_callback);
    }

    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        // Invalid inputs.
        if inputs.len() != FedCmFeature::COUNT {
            task_runner.post(move || callback(&None));
            return;
        }

        let result: f32 = 1.0;
        task_runner.post(move || callback(&Some(vec![result])));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for FedCmUserModel {
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                FED_CM_USER_MIN_SIGNAL_COLLECTION_LENGTH,
                FED_CM_USER_SIGNAL_STORAGE_LENGTH,
            );

            // Set output config.
            writer.add_output_config_for_binary_classifier(
                0.5,
                FED_CM_USER_LOUD_LABEL,
                FED_CM_USER_QUIET_LABEL,
            );
            writer.add_predicted_result_ttl_in_output_config(
                Vec::new(),
                FED_CM_USER_RESULT_TTL_DAYS,
                TimeUnit::DAY,
            );

            // Set features.
            writer.add_features(&FED_CM_USER_UMA_FEATURES);
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedder::default_model::test_support::{binary_label, execute, fetch};

    const LOUD: &str = "FedCmUserLoud";
    const QUIET: &str = "FedCmUserQuiet";

    fn label(inputs: &[f32]) -> Option<&'static str> {
        execute(&FedCmUserModel::new(), inputs)
            .map(|result| binary_label(result[0], 0.5, LOUD, QUIET))
    }

    #[test]
    fn init_and_fetch_model() {
        let (segment, metadata, version) = fetch(&FedCmUserModel::new());
        assert_eq!(
            segment,
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_FEDCM_USER
        );
        assert_eq!(version, MODEL_VERSION);
        assert_eq!(metadata.input_features.len(), FedCmFeature::COUNT);
    }

    #[test]
    fn execute_model_with_input() {
        // Invalid input: no result.
        assert_eq!(execute(&FedCmUserModel::new(), &[]), None);

        // FedCM Loud UI for every valid input.
        let mut input = vec![0.0; FedCmFeature::COUNT];
        assert_eq!(label(&input), Some(LOUD));

        input[FedCmFeature::AccountsDialogShown as usize] = 1.0;
        input[FedCmFeature::RequestIdToken as usize] = 1.0;
        assert_eq!(label(&input), Some(LOUD));

        let mut input = vec![0.0; FedCmFeature::COUNT];
        input[FedCmFeature::AccountsDialogShown as usize] = 1.0;
        input[FedCmFeature::CancelReason as usize] = 1.0;
        assert_eq!(label(&input), Some(LOUD));

        let mut input = vec![0.0; FedCmFeature::COUNT];
        input[FedCmFeature::AccountsDialogShown as usize] = 1.0;
        input[FedCmFeature::CancelReason as usize] = 3.0;
        input[FedCmFeature::IsSignInUser as usize] = 1.0;
        assert_eq!(label(&input), Some(LOUD));

        let mut input = vec![0.0; FedCmFeature::COUNT];
        input[FedCmFeature::AccountsDialogShown as usize] = 2.0;
        input[FedCmFeature::CancelReason as usize] = 5.0;
        assert_eq!(label(&input), Some(LOUD));
    }

    #[test]
    fn config_follows_feature_flag() {
        let mut features = FeatureList::default();
        assert!(FedCmUserModel::get_config(&features).is_some());
        features.set_enabled(&SEGMENTATION_PLATFORM_FEDCM_USER, false);
        assert!(FedCmUserModel::get_config(&features).is_none());
    }
}
