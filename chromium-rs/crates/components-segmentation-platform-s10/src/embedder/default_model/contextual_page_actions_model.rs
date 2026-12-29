// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/contextual_page_actions_model.h`
//! and `contextual_page_actions_model.cc`.
//!
//! The C++ reads the feature parameters at execution time from the global
//! feature list. Here the model keeps a copy of the feature list it was made
//! with, and reads the parameters from it.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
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
use components_segmentation_platform_s1::public::constants::{
    CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_DISCOUNTS,
    CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_PRICE_INSIGHTS,
    CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_PRICE_TRACKING,
    CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_READER_MODE,
    CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_TAB_GROUPING, CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_DISCOUNTS,
    CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_INSIGHTS,
    CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_TRACKING,
    CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_READER_MODE,
    CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_TAB_GROUPING,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};
use components_segmentation_platform_s2::public::features::{
    CONTEXTUAL_PAGE_ACTION_TAB_GROUP_PARAM_SHOW_WHEN_NOT_CLICKED_IN_LAST_DAY,
    CONTEXTUAL_PAGE_ACTION_TAB_GROUP_PARAM_THROTTLE_ON_NEW_TAB,
};

/// `kLabelInputSize`.
const LABEL_INPUT_SIZE: usize = 5;
/// `kSegmentId`.
const SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_CONTEXTUAL_PAGE_ACTION_PRICE_TRACKING;
/// `kOneDayInSeconds`.
const ONE_DAY_IN_SECONDS: i64 = 86400;
/// The threshold that separates labels with score zero from non-zero values.
const THRESHOLD: f32 = 0.1;
/// The model version of the C++ `kModelVersion`.
const MODEL_VERSION: i64 = 1;

/// `kContextualPageActionModelLabels`.
const LABELS: [&str; LABEL_INPUT_SIZE] = [
    CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_DISCOUNTS,
    CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_INSIGHTS,
    CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_TRACKING,
    CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_READER_MODE,
    CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_TAB_GROUPING,
];

/// `kNonContextualActionEnumIds`: the stable buttons that can show in the
/// toolbar of Chrome's tabbed activity.
const NON_CONTEXTUAL_ACTION_ENUM_IDS: [i32; 7] = [
    2,  // AdaptiveToolbarButtonVariant::kNewTab
    3,  // AdaptiveToolbarButtonVariant::kShare
    4,  // AdaptiveToolbarButtonVariant::kVoice
    8,  // AdaptiveToolbarButtonVariant::kTranslate
    9,  // AdaptiveToolbarButtonVariant::kAddToBookmarks
    10, // AdaptiveToolbarButtonVariant::kReadAloud
    13, // AdaptiveToolbarButtonVariant::kPageSummary
];

/// `kTabGroupingEnumId`.
const TAB_GROUPING_ENUM_ID: [i32; 1] = [
    16, // AdaptiveToolbarButtonVariant::kTabGrouping
];

/// `kUmaFeatures`.
const UMA_FEATURES: [UMAFeature; 3] = [
    // For throttling based on non-contextual actions.
    UMAFeature::from_enum_histogram(
        "Android.AdaptiveToolbarButton.Clicked",
        1,
        &NON_CONTEXTUAL_ACTION_ENUM_IDS,
    ),
    // For getting the shown count of tab grouping action.
    UMAFeature::from_enum_histogram(
        "Android.AdaptiveToolbarButton.Variant.OnPageLoad",
        1,
        &TAB_GROUPING_ENUM_ID,
    ),
    // For getting the clicked count of tab grouping action.
    UMAFeature::from_enum_histogram(
        "Android.AdaptiveToolbarButton.Clicked",
        1,
        &TAB_GROUPING_ENUM_ID,
    ),
];

/// `CreateCustomInput(name)`: a custom input filled from the input context,
/// with the `name` additional argument.
const DISCOUNTS_INPUT: CustomInput = CustomInput {
    tensor_length: 1,
    fill_policy: CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT,
    default_value: DefaultValue::NotSet,
    name: Some("discounts_input"),
    args: &[("name", CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_DISCOUNTS)],
};

const PRICE_INSIGHTS_INPUT: CustomInput = CustomInput {
    tensor_length: 1,
    fill_policy: CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT,
    default_value: DefaultValue::NotSet,
    name: Some("price_insights_input"),
    args: &[("name", CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_PRICE_INSIGHTS)],
};

const PRICE_TRACKING_INPUT: CustomInput = CustomInput {
    tensor_length: 1,
    fill_policy: CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT,
    default_value: DefaultValue::NotSet,
    name: Some("price_tracking_input"),
    args: &[("name", CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_PRICE_TRACKING)],
};

const READER_MODE_INPUT: CustomInput = CustomInput {
    tensor_length: 1,
    fill_policy: CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT,
    default_value: DefaultValue::NotSet,
    name: Some("reader_mode_input"),
    args: &[("name", CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_READER_MODE)],
};

const TAB_GROUPING_INPUT: CustomInput = CustomInput {
    tensor_length: 1,
    fill_policy: CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT,
    default_value: DefaultValue::NotSet,
    name: Some("tab_grouping_input"),
    args: &[("name", CONTEXTUAL_PAGE_ACTION_MODEL_INPUT_TAB_GROUPING)],
};

/// The custom inputs, in the order of the C++ `GetModelConfig`.
const CUSTOM_INPUTS: [CustomInput; LABEL_INPUT_SIZE] = [
    DISCOUNTS_INPUT,
    PRICE_INSIGHTS_INPUT,
    PRICE_TRACKING_INPUT,
    READER_MODE_INPUT,
    TAB_GROUPING_INPUT,
];

/// `ContextualPageActionsModel`: scores the contextual page actions of the
/// toolbar.
#[derive(Debug, Clone)]
pub struct ContextualPageActionsModel {
    features: FeatureList,
}

impl ContextualPageActionsModel {
    /// `kShareOutputCollectionDelayInSec`.
    pub const SHARE_OUTPUT_COLLECTION_DELAY_IN_SEC: i64 = 300;

    /// `ContextualPageActionsModel::ContextualPageActionsModel`. The feature
    /// parameters are read from `features` when the model is executed.
    pub fn new(features: FeatureList) -> Self {
        ContextualPageActionsModel { features }
    }
}

impl ModelProvider for ContextualPageActionsModel {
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

    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        // Invalid inputs.
        if inputs.len() != LABEL_INPUT_SIZE + UMA_FEATURES.len() {
            task_runner.post(move || callback(&None));
            return;
        }

        let has_discounts = inputs[0] != 0.0;
        let has_price_insights = inputs[1] != 0.0;
        let can_track_price = inputs[2] != 0.0;
        let has_reader_mode = inputs[3] != 0.0;
        let has_tab_grouping_suggestions = inputs[4] != 0.0;
        // Start of UMA features.
        let non_contextual_click_count = inputs[LABEL_INPUT_SIZE];
        let tab_group_shown_count = inputs[LABEL_INPUT_SIZE + 1];
        let tab_group_clicked_count = inputs[LABEL_INPUT_SIZE + 2];

        // Create response.
        let mut response: Vec<f32> = vec![0.0; LABEL_INPUT_SIZE];
        response[0] = bool_to_float(has_discounts);
        response[1] = bool_to_float(has_price_insights);
        response[2] = bool_to_float(can_track_price);
        response[3] = bool_to_float(has_reader_mode);

        let mut show_tab_grouping = has_tab_grouping_suggestions;
        if CONTEXTUAL_PAGE_ACTION_TAB_GROUP_PARAM_THROTTLE_ON_NEW_TAB.get(&self.features) {
            show_tab_grouping &= non_contextual_click_count == 0.0;
        }
        if CONTEXTUAL_PAGE_ACTION_TAB_GROUP_PARAM_SHOW_WHEN_NOT_CLICKED_IN_LAST_DAY
            .get(&self.features)
        {
            show_tab_grouping &= !(tab_group_shown_count > 0.0 && tab_group_clicked_count == 0.0);
        }
        response[4] = bool_to_float(show_tab_grouping);

        task_runner.post(move || callback(&Some(response)));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

/// `bool` to `float`, as C++ converts it.
fn bool_to_float(value: bool) -> f32 {
    if value {
        1.0
    } else {
        0.0
    }
}

impl DefaultModelProvider for ContextualPageActionsModel {
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_segmentation_metadata_config(
                TimeUnit::SECOND,
                1,
                ONE_DAY_IN_SECONDS,
                0,
                ONE_DAY_IN_SECONDS,
            );

            // Add the custom inputs.
            for custom_input in &CUSTOM_INPUTS {
                writer.add_custom_input(custom_input);
            }

            writer.add_uma_features(&UMA_FEATURES, false);

            // Set output config, labels, and classifier.
            writer.add_output_config_for_multi_class_classifier(&LABELS, 1, Some(THRESHOLD));
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedder::default_model::test_support::{execute, fetch};
    use components_segmentation_platform_s2::public::features::CONTEXTUAL_PAGE_ACTION_TAB_GROUP_THROTTLING;

    /// The request of the C++ `GetRequestInput`.
    #[allow(clippy::too_many_arguments)]
    fn request(
        has_price_insights: bool,
        has_price_tracking: bool,
        has_reader_mode: bool,
        has_discounts: bool,
        has_tab_grouping_suggestions: bool,
        non_contextual_click_count: f32,
        tab_group_shown_count: f32,
        tab_group_clicked_count: f32,
    ) -> Vec<f32> {
        vec![
            bool_to_float(has_discounts),
            bool_to_float(has_price_insights),
            bool_to_float(has_price_tracking),
            bool_to_float(has_reader_mode),
            bool_to_float(has_tab_grouping_suggestions),
            non_contextual_click_count,
            tab_group_shown_count,
            tab_group_clicked_count,
        ]
    }

    /// `ExpectedResponse` of the C++ test, for the five labels.
    fn expected_response(
        has_price_insights: bool,
        has_price_tracking: bool,
        has_reader_mode: bool,
        has_discounts: bool,
        has_tab_grouping_suggestions: bool,
    ) -> Vec<f32> {
        vec![
            bool_to_float(has_discounts),
            bool_to_float(has_price_insights),
            bool_to_float(has_price_tracking),
            bool_to_float(has_reader_mode),
            bool_to_float(has_tab_grouping_suggestions),
        ]
    }

    /// The labels that the classifier gives the response: the label of the
    /// highest score, the first one on a tie, if it reaches the threshold.
    fn top_label(response: &[f32]) -> Option<&'static str> {
        let mut best: Option<(usize, f32)> = None;
        for (index, value) in response.iter().enumerate() {
            if best.is_none_or(|(_, best_value)| *value > best_value) {
                best = Some((index, *value));
            }
        }
        match best {
            Some((index, value)) if value >= THRESHOLD => Some(LABELS[index]),
            _ => None,
        }
    }

    /// Runs the model and checks the response, then the classifier label.
    fn check(
        model: &ContextualPageActionsModel,
        input: &[f32],
        expected: &[f32],
        label: Option<&str>,
    ) {
        let response = execute(model, input).expect("the model gives a result");
        assert_eq!(response, expected);
        assert_eq!(top_label(&response), label);
    }

    #[test]
    fn init_and_fetch_model() {
        let (segment, metadata, version) =
            fetch(&ContextualPageActionsModel::new(FeatureList::default()));
        assert_eq!(segment, SEGMENT_ID);
        assert_eq!(version, MODEL_VERSION);
        assert_eq!(
            metadata.input_features.len(),
            CUSTOM_INPUTS.len() + UMA_FEATURES.len()
        );
    }

    #[test]
    fn execute_model_with_input() {
        let model = ContextualPageActionsModel::new(FeatureList::default());
        // Input vector empty.
        assert_eq!(execute(&model, &[]), None);

        let cases = [
            (
                request(false, false, false, false, false, 0.0, 0.0, 0.0),
                expected_response(false, false, false, false, false),
                None,
            ),
            (
                request(true, false, false, false, false, 0.0, 0.0, 0.0),
                expected_response(true, false, false, false, false),
                Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_INSIGHTS),
            ),
            (
                request(false, true, false, false, false, 0.0, 0.0, 0.0),
                expected_response(false, true, false, false, false),
                Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_TRACKING),
            ),
            (
                request(false, false, true, false, false, 0.0, 0.0, 0.0),
                expected_response(false, false, true, false, false),
                Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_READER_MODE),
            ),
            (
                request(true, false, true, false, false, 0.0, 0.0, 0.0),
                expected_response(true, false, true, false, false),
                Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_INSIGHTS),
            ),
            (
                request(true, true, false, false, false, 0.0, 0.0, 0.0),
                expected_response(true, true, false, false, false),
                Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_INSIGHTS),
            ),
            (
                request(false, true, true, false, false, 0.0, 0.0, 0.0),
                expected_response(false, true, true, false, false),
                Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_TRACKING),
            ),
            (
                request(true, true, true, false, false, 0.0, 0.0, 0.0),
                expected_response(true, true, true, false, false),
                Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_PRICE_INSIGHTS),
            ),
            (
                request(true, true, true, true, false, 0.0, 0.0, 0.0),
                expected_response(true, true, true, true, false),
                Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_DISCOUNTS),
            ),
        ];
        for (input, expected, label) in cases {
            check(&model, &input, &expected, label);
        }
    }

    #[test]
    fn execute_model_with_input_tab_suggestions() {
        let model = ContextualPageActionsModel::new(FeatureList::default());
        // Tab group suggestions only.
        check(
            &model,
            &request(false, false, false, false, true, 0.0, 0.0, 0.0),
            &expected_response(false, false, false, false, true),
            Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_TAB_GROUPING),
        );
        // Discounts has greater priority than tab group suggestions.
        check(
            &model,
            &request(true, false, false, true, true, 0.0, 0.0, 0.0),
            &expected_response(true, false, false, true, true),
            Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_DISCOUNTS),
        );
    }

    #[test]
    fn tab_suggestions_throttling_on_new_tab() {
        let mut features = FeatureList::default();
        features.set_param(
            &CONTEXTUAL_PAGE_ACTION_TAB_GROUP_THROTTLING,
            "throttle_on_new_tab",
            "true",
        );
        let model = ContextualPageActionsModel::new(features);

        // Tab group suggestions = 1.
        check(
            &model,
            &request(false, false, false, false, true, 0.0, 0.0, 0.0),
            &[0.0, 0.0, 0.0, 0.0, 1.0],
            Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_TAB_GROUPING),
        );
        // Non contextual click = 1: the group suggestions are ignored.
        check(
            &model,
            &request(false, false, false, false, true, 1.0, 0.0, 0.0),
            &[0.0, 0.0, 0.0, 0.0, 0.0],
            None,
        );
        // Tab group shown but not clicked: the suggestions are still shown.
        check(
            &model,
            &request(false, false, false, false, true, 0.0, 1.0, 0.0),
            &[0.0, 0.0, 0.0, 0.0, 1.0],
            Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_TAB_GROUPING),
        );
    }

    #[test]
    fn tab_suggestions_throttling_show_when_not_clicked() {
        let mut features = FeatureList::default();
        features.set_param(
            &CONTEXTUAL_PAGE_ACTION_TAB_GROUP_THROTTLING,
            "show_when_not_clicked_in_last_day",
            "true",
        );
        let model = ContextualPageActionsModel::new(features);

        // Tab group suggestions = 1.
        check(
            &model,
            &request(false, false, false, false, true, 0.0, 0.0, 0.0),
            &[0.0, 0.0, 0.0, 0.0, 1.0],
            Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_TAB_GROUPING),
        );
        // Non contextual click = 1 is not used here: the suggestions show.
        check(
            &model,
            &request(false, false, false, false, true, 1.0, 0.0, 0.0),
            &[0.0, 0.0, 0.0, 0.0, 1.0],
            Some(CONTEXTUAL_PAGE_ACTION_MODEL_LABEL_TAB_GROUPING),
        );
        // Tab group shown but not clicked: the suggestions are hidden.
        check(
            &model,
            &request(false, false, false, false, true, 0.0, 1.0, 0.0),
            &[0.0, 0.0, 0.0, 0.0, 0.0],
            None,
        );
    }
}
