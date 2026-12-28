// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/frequent_feature_user_model.{h,cc}`.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use components_segmentation_platform_s1::internal::metadata::metadata_writer::features::{
    uma_enum, user_action,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    FeaturePair, MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    segment_id_to_histogram_variant, FREQUENT_FEATURE_USER_KEY, FREQUENT_FEATURE_USER_UMA_NAME,
    LEGACY_NEGATIVE_LABEL,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request, Response,
};
use components_segmentation_platform_s2::public::features::FREQUENT_FEATURE_USER_SEGMENT_FEATURE;

/// `kFrequentFeatureUserSegmentId`.
const FREQUENT_FEATURE_USER_SEGMENT_ID: SegmentId = SegmentId::FREQUENT_FEATURE_USER_SEGMENT;
/// `kSignalStorageLength`.
const SIGNAL_STORAGE_LENGTH: i32 = 28;
/// `kMinSignalCollectionLength`.
const MIN_SIGNAL_COLLECTION_LENGTH: i32 = 7;
/// `kModelVersion` of `GetModelConfig`.
const MODEL_VERSION: i64 = 2;
/// The default TTL of the predicted results, in days.
const DEFAULT_TTL_IN_DAYS: i64 = 7;

/// `kUrlOnly`.
const URL_ONLY: [i32; 1] = [0];
/// `kSearchOnly`.
const SEARCH_ONLY: [i32; 1] = [1];

/// `FrequentFeatureUserModel::Feature`: the indices of the inputs of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Feature {
    MobileMenuAddToBookmarks = 0,
    MobileMenuTranslate = 1,
    SuggestionsContentOpened = 2,
    MobileMenuAllBookmarks = 3,
    MobileBookmarkManagerEntryOpened = 4,
    AutofillCreditCard = 5,
    PasswordManagerAutofilled = 6,
    MobileNtpMostVisited = 7,
    OmniboxUrl = 8,
    OmniboxSearch = 9,
}

/// `FrequentFeatureUserModel::kFeatureCount`.
pub const FEATURE_COUNT: usize = 10;

/// `kUMAFeatures`: the features of the model, in the order of `Feature`.
const UMA_FEATURES: [FeaturePair<Feature>; FEATURE_COUNT] = [
    (
        Feature::MobileMenuAddToBookmarks,
        user_action("MobileMenuAddToBookmarks", 7),
    ),
    (
        Feature::MobileMenuTranslate,
        user_action("MobileMenuTranslate", 7),
    ),
    (
        Feature::SuggestionsContentOpened,
        user_action("Suggestions.Content.Opened", 7),
    ),
    (
        Feature::MobileMenuAllBookmarks,
        user_action("MobileMenuAllBookmarks", 7),
    ),
    (
        Feature::MobileBookmarkManagerEntryOpened,
        user_action("MobileBookmarkManagerEntryOpened", 7),
    ),
    (
        Feature::AutofillCreditCard,
        user_action("Autofill.KeyMetrics.FillingAssistance.CreditCard", 7),
    ),
    (
        Feature::PasswordManagerAutofilled,
        user_action("PasswordManager_Autofilled", 7),
    ),
    (
        Feature::MobileNtpMostVisited,
        user_action("MobileNTPMostVisited", 7),
    ),
    (
        Feature::OmniboxUrl,
        uma_enum(
            "Omnibox.SuggestionUsed.ClientSummarizedResultType",
            7,
            &URL_ONLY,
        ),
    ),
    (
        Feature::OmniboxSearch,
        uma_enum(
            "Omnibox.SuggestionUsed.ClientSummarizedResultType",
            7,
            &SEARCH_ONLY,
        ),
    ),
];

/// `FrequentFeatureUserModel`: a default model that predicts whether the user
/// searches in the omnibox after using the other features.
#[derive(Debug, Default)]
pub struct FrequentFeatureUserModel;

impl FrequentFeatureUserModel {
    /// `FrequentFeatureUserModel::FrequentFeatureUserModel`.
    pub fn new() -> Self {
        FrequentFeatureUserModel
    }

    /// `FrequentFeatureUserModel::GetConfig`: the config, or `None` when the
    /// feature flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&FREQUENT_FEATURE_USER_SEGMENT_FEATURE) {
            return None;
        }
        let mut config = Config {
            segmentation_key: FREQUENT_FEATURE_USER_KEY.to_string(),
            segmentation_uma_name: FREQUENT_FEATURE_USER_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            SegmentId::FREQUENT_FEATURE_USER_SEGMENT,
            Some(Box::new(FrequentFeatureUserModel::new())),
        );
        config.auto_execute_and_cache = true;
        config.is_boolean_segment = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for FrequentFeatureUserModel {
    fn segment_id(&self) -> SegmentId {
        FREQUENT_FEATURE_USER_SEGMENT_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        default_init_and_fetch_model(self, hasher, model_updated_callback);
    }

    /// `FrequentFeatureUserModel::ExecuteModelWithInput`.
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

        // The C++ `total += inputs[i]` adds a float to an int, so the sum is
        // computed as a float and then cut to an int.
        let mut total_non_search_feature: i32 = 0;
        for input in &inputs[..=Feature::OmniboxUrl as usize] {
            total_non_search_feature = (total_non_search_feature as f32 + input) as i32;
        }

        let result: f32 =
            if total_non_search_feature > 0 && inputs[Feature::OmniboxSearch as usize] > 0.0 {
                1.0
            } else {
                0.0
            };
        // `ModelProvider::Response(1, result)` is a vector with one value.
        let response: Response = vec![result];
        task_runner.post(move || callback(&Some(response)));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for FrequentFeatureUserModel {
    /// `FrequentFeatureUserModel::GetModelConfig`.
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                MIN_SIGNAL_COLLECTION_LENGTH,
                SIGNAL_STORAGE_LENGTH,
            );

            writer.add_output_config_for_binary_classifier(
                0.5,
                &segment_id_to_histogram_variant(SegmentId::FREQUENT_FEATURE_USER_SEGMENT),
                LEGACY_NEGATIVE_LABEL,
            );
            writer.add_predicted_result_ttl_in_output_config(
                Vec::new(),
                DEFAULT_TTL_IN_DAYS,
                TimeUnit::DAY,
            );

            // Set features.
            writer.add_feature_set(&UMA_FEATURES);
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

    fn inputs_with(features: &[(Feature, f32)]) -> Vec<f32> {
        let mut inputs = vec![0.0; FEATURE_COUNT];
        for (feature, value) in features {
            inputs[*feature as usize] = *value;
        }
        inputs
    }

    #[test]
    fn init_and_fetch_model() {
        let _metadata = expect_init_and_fetch_model(&FrequentFeatureUserModel::new());
    }

    #[test]
    fn execute_model_with_input() {
        let model = FrequentFeatureUserModel::new();
        let metadata = expect_init_and_fetch_model(&model);
        let segment_label =
            segment_id_to_histogram_variant(SegmentId::FREQUENT_FEATURE_USER_SEGMENT);

        let inputs1 = inputs_with(&[]);
        expect_classifier_results(&model, &metadata, &inputs1, &[LEGACY_NEGATIVE_LABEL]);
        expect_execution_with_input(&model, &inputs1, Some(&[0.0][..]));

        let inputs2 = inputs_with(&[(Feature::MobileMenuAddToBookmarks, 1.0)]);
        expect_classifier_results(&model, &metadata, &inputs2, &[LEGACY_NEGATIVE_LABEL]);
        expect_execution_with_input(&model, &inputs2, Some(&[0.0][..]));

        let inputs3 = inputs_with(&[(Feature::SuggestionsContentOpened, 2.0)]);
        expect_classifier_results(&model, &metadata, &inputs3, &[LEGACY_NEGATIVE_LABEL]);
        expect_execution_with_input(&model, &inputs3, Some(&[0.0][..]));

        let inputs4 = inputs_with(&[(Feature::OmniboxUrl, 1.0)]);
        expect_classifier_results(&model, &metadata, &inputs4, &[LEGACY_NEGATIVE_LABEL]);
        expect_execution_with_input(&model, &inputs4, Some(&[0.0][..]));

        let inputs5 = inputs_with(&[
            (Feature::PasswordManagerAutofilled, 3.0),
            (Feature::OmniboxUrl, 1.0),
        ]);
        expect_classifier_results(&model, &metadata, &inputs5, &[LEGACY_NEGATIVE_LABEL]);
        expect_execution_with_input(&model, &inputs5, Some(&[0.0][..]));

        let inputs6 = inputs_with(&[(Feature::OmniboxSearch, 1.0)]);
        expect_classifier_results(&model, &metadata, &inputs6, &[LEGACY_NEGATIVE_LABEL]);
        expect_execution_with_input(&model, &inputs6, Some(&[0.0][..]));

        let inputs7 = inputs_with(&[
            (Feature::AutofillCreditCard, 1.0),
            (Feature::OmniboxSearch, 1.0),
        ]);
        expect_classifier_results(&model, &metadata, &inputs7, &[segment_label.as_str()]);
        expect_execution_with_input(&model, &inputs7, Some(&[1.0][..]));

        let inputs8 = inputs_with(&[(Feature::OmniboxUrl, 1.0), (Feature::OmniboxSearch, 1.0)]);
        expect_classifier_results(&model, &metadata, &inputs8, &[segment_label.as_str()]);
        expect_execution_with_input(&model, &inputs8, Some(&[1.0][..]));

        let inputs9 = inputs_with(&[
            (Feature::SuggestionsContentOpened, 1.0),
            (Feature::MobileBookmarkManagerEntryOpened, 2.0),
            (Feature::OmniboxSearch, 1.0),
        ]);
        expect_classifier_results(&model, &metadata, &inputs9, &[segment_label.as_str()]);
        expect_execution_with_input(&model, &inputs9, Some(&[1.0][..]));
    }
}
