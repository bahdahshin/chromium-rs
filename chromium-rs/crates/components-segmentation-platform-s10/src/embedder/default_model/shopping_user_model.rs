// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/shopping_user_model.h`
//! and `shopping_user_model.cc`.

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
    LEGACY_NEGATIVE_LABEL, SHOPPING_USER_SEGMENTATION_KEY, SHOPPING_USER_UMA_NAME,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};
use components_segmentation_platform_s2::public::features::SHOPPING_USER_SEGMENT_FEATURE;

/// `kShoppingUserSegmentId`.
const SHOPPING_USER_SEGMENT_ID: SegmentId =
    SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHOPPING_USER;
const SHOPPING_USER_SIGNAL_STORAGE_LENGTH: i32 = 28;
const SHOPPING_USER_MIN_SIGNAL_COLLECTION_LENGTH: i32 = 0;
const MODEL_VERSION: i64 = 3;

/// `kProductDetailAvailableEnums`.
const PRODUCT_DETAIL_AVAILABLE_ENUMS: [i32; 1] = [1];
/// `kShoppingUserDefaultValue`.
const SHOPPING_USER_DEFAULT_VALUE: [f32; 1] = [0.0];

/// `kShoppingUserUMAFeatures`.
const SHOPPING_USER_UMA_FEATURES: [UMAFeature; 3] = [
    UMAFeature::from_enum_histogram(
        "Commerce.PriceDrops.ActiveTabNavigationComplete.IsProductDetailPage",
        7,
        &PRODUCT_DETAIL_AVAILABLE_ENUMS,
    ),
    UMAFeature::from_user_action("Autofill_PolledCreditCardSuggestions", 7),
    UMAFeature::from_value_histogram(
        "IOS.ParcelTracking.Tracked.AutoTrack",
        7,
        Aggregation::LATEST_OR_DEFAULT,
        &SHOPPING_USER_DEFAULT_VALUE,
    ),
];

/// The custom input of the model: the total count of shopping bookmarks.
const SHOPPING_USER_CUSTOM_INPUT: CustomInput = CustomInput {
    tensor_length: 1,
    fill_policy: CustomInput_FillPolicy::FILL_FROM_SHOPPING_SERVICE,
    default_value: DefaultValue::NotSet,
    name: Some("TotalShoppingBookmarkCount"),
    args: &[],
};

/// `ShoppingUserModel`: predicts whether the user is a shopping user.
#[derive(Debug, Default)]
pub struct ShoppingUserModel;

impl ShoppingUserModel {
    /// `ShoppingUserModel::ShoppingUserModel`.
    pub fn new() -> Self {
        ShoppingUserModel
    }

    /// `ShoppingUserModel::GetConfig`: the config, or `None` when the feature
    /// flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SHOPPING_USER_SEGMENT_FEATURE) {
            return None;
        }
        let mut config = Config {
            segmentation_key: SHOPPING_USER_SEGMENTATION_KEY.to_string(),
            segmentation_uma_name: SHOPPING_USER_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.auto_execute_and_cache = true;
        config.add_segment_id_with_provider(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHOPPING_USER,
            Some(Box::new(ShoppingUserModel::new())),
        );
        config.is_boolean_segment = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for ShoppingUserModel {
    fn segment_id(&self) -> SegmentId {
        SHOPPING_USER_SEGMENT_ID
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
        // Invalid inputs: the UMA features and one custom input.
        if inputs.len() != SHOPPING_USER_UMA_FEATURES.len() + 1 {
            task_runner.post(move || callback(&None));
            return;
        }

        // Determine if the user is a shopping user using price tracking, price
        // drop, product detail page info, etc. features count.
        let shopping = inputs[0] > 1.0 || inputs[1] > 1.0 || inputs[2] > 0.0 || inputs[3] > 0.0;
        let result: f32 = if shopping { 1.0 } else { 0.0 };

        task_runner.post(move || callback(&Some(vec![result])));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for ShoppingUserModel {
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                SHOPPING_USER_MIN_SIGNAL_COLLECTION_LENGTH,
                SHOPPING_USER_SIGNAL_STORAGE_LENGTH,
            );

            // Set features.
            writer.add_uma_features(&SHOPPING_USER_UMA_FEATURES, false);

            // Adding custom inputs.
            writer.add_custom_input(&SHOPPING_USER_CUSTOM_INPUT);

            // Set OutputConfig.
            writer.add_output_config_for_binary_classifier(
                0.5,
                SHOPPING_USER_UMA_NAME,
                LEGACY_NEGATIVE_LABEL,
            );
            writer.add_predicted_result_ttl_in_output_config(Vec::new(), 2, TimeUnit::DAY);
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedder::default_model::test_support::{binary_label, execute, fetch};

    fn label(inputs: &[f32]) -> Option<&'static str> {
        execute(&ShoppingUserModel::new(), inputs).map(|result| {
            binary_label(
                result[0],
                0.5,
                SHOPPING_USER_UMA_NAME,
                LEGACY_NEGATIVE_LABEL,
            )
        })
    }

    #[test]
    fn init_and_fetch_model() {
        let (segment, metadata, version) = fetch(&ShoppingUserModel::new());
        assert_eq!(segment, SHOPPING_USER_SEGMENT_ID);
        assert_eq!(version, MODEL_VERSION);
        assert_eq!(
            metadata.input_features.len(),
            SHOPPING_USER_UMA_FEATURES.len() + 1
        );
    }

    #[test]
    fn execute_model_with_input() {
        assert_eq!(execute(&ShoppingUserModel::new(), &[]), None);

        // Up to one shopping feature is not a shopping user.
        assert_eq!(label(&[0.0, 0.0, 0.0, 0.0]), Some(LEGACY_NEGATIVE_LABEL));
        assert_eq!(label(&[1.0, 0.0, 0.0, 0.0]), Some(LEGACY_NEGATIVE_LABEL));
        assert_eq!(label(&[1.0, 1.0, 0.0, 0.0]), Some(LEGACY_NEGATIVE_LABEL));

        // More than one shopping feature is a shopping user.
        assert_eq!(label(&[1.0, 2.0, 0.0, 0.0]), Some(SHOPPING_USER_UMA_NAME));
        assert_eq!(label(&[2.0, 2.0, 1.0, 1.0]), Some(SHOPPING_USER_UMA_NAME));

        // Invalid input.
        assert_eq!(label(&[1.0, 1.0, 1.0, 1.0, 1.0]), None);
        assert_eq!(label(&[0.0]), None);
        assert_eq!(label(&[2.0; 8]), None);
    }

    #[test]
    fn config_follows_feature_flag() {
        let mut features = FeatureList::default();
        assert!(ShoppingUserModel::get_config(&features).is_some());
        features.set_enabled(&SHOPPING_USER_SEGMENT_FEATURE, false);
        assert!(ShoppingUserModel::get_config(&features).is_none());
    }
}
