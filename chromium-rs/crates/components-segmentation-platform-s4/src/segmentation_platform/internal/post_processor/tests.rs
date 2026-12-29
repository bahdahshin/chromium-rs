// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `post_processor_unittest.cc`. The output configs that the C++ builds
//! with `MetadataWriter` are built here as protos, with the same labels, TTLs
//! and thresholds.

use std::collections::BTreeMap;

use crate::system_clock::now as time_now;
use chromium_base::time::TimeDelta;
use chromium_proto::components::segmentation_platform::public::proto::output_config::{
    OutputConfig, PredictedResultTTL, Predictor, Predictor_BinaryClassifier,
    Predictor_BinnedClassifier, Predictor_BinnedClassifier_Bin, Predictor_GenericPredictor,
    Predictor_MultiClassClassifier, Predictor_PredictorTypeOneof, TimeUnit,
};
use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use components_segmentation_platform_s3::internal::metadata::metadata_utils::create_prediction_result;

use super::PostProcessor;
use crate::segmentation_platform::public::result::{
    ClassificationResult, PredictionStatus, RawResult,
};

// Labels for BinaryClassifier.
const NOT_SHOW_SHARE: &str = "Not Show Share";
const SHOW_SHARE: &str = "Show Share";

// TTL for BinaryClassifier labels.
const SHOW_SHARE_TTL: u64 = 3;
const DEFAULT_TTL: u64 = 5;

// Labels for MultiClassClassifier.
const NEW_TAB_USER: &str = "NewTab";
const SHARE_USER: &str = "Share";
const SHOPPING_USER: &str = "Shopping";
const VOICE_USER: &str = "Voice";

// TTL for MultiClassClassifier labels.
const NEW_TAB_USER_TTL: u64 = 1;
const SHARE_USER_TTL: u64 = 2;
const SHOPPING_USER_TTL: u64 = 3;
const VOICE_USER_TTL: u64 = 4;

// Labels for BinnedClassifier.
const LOW_USED: &str = "Low";
const MEDIUM_USED: &str = "Medium";
const HIGH_USED: &str = "High";
const UNDERFLOW_LABEL: &str = "Underflow";

fn strings(labels: &[&str]) -> Vec<String> {
    labels.iter().map(|label| label.to_string()).collect()
}

fn ttl_map(entries: &[(&str, u64)]) -> BTreeMap<String, u64> {
    entries
        .iter()
        .map(|(label, ttl)| (label.to_string(), *ttl))
        .collect()
}

/// `GetTestOutputConfigForBinaryClassifier`.
fn output_config_for_binary_classifier() -> OutputConfig {
    OutputConfig {
        predictor: Some(Predictor {
            PredictorType: Some(Predictor_PredictorTypeOneof::BinaryClassifier(
                Predictor_BinaryClassifier {
                    threshold: Some(0.5),
                    positive_label: Some(SHOW_SHARE.to_string()),
                    negative_label: Some(NOT_SHOW_SHARE.to_string()),
                    ..Default::default()
                },
            )),
            ..Default::default()
        }),
        predicted_result_ttl: Some(PredictedResultTTL {
            top_label_to_ttl_map: ttl_map(&[(SHOW_SHARE, SHOW_SHARE_TTL)]),
            default_ttl: Some(DEFAULT_TTL),
            time_unit: Some(TimeUnit::DAY),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `GetTestOutputConfigForMultiClassClassifier` with a single threshold.
fn output_config_for_multi_class_classifier(
    top_k_outputs: i64,
    threshold: Option<f32>,
) -> OutputConfig {
    OutputConfig {
        predictor: Some(Predictor {
            PredictorType: Some(Predictor_PredictorTypeOneof::MultiClassClassifier(
                Predictor_MultiClassClassifier {
                    top_k_outputs: Some(top_k_outputs),
                    class_labels: strings(&[SHARE_USER, NEW_TAB_USER, VOICE_USER, SHOPPING_USER]),
                    threshold,
                    ..Default::default()
                },
            )),
            ..Default::default()
        }),
        predicted_result_ttl: Some(multi_class_ttl()),
        ..Default::default()
    }
}

/// `GetTestOutputConfigForMultiClassClassifier` with per-class thresholds.
fn output_config_for_multi_class_classifier_with_thresholds(
    top_k_outputs: i64,
    per_class_thresholds: &[f32],
) -> OutputConfig {
    OutputConfig {
        predictor: Some(Predictor {
            PredictorType: Some(Predictor_PredictorTypeOneof::MultiClassClassifier(
                Predictor_MultiClassClassifier {
                    top_k_outputs: Some(top_k_outputs),
                    class_labels: strings(&[SHARE_USER, NEW_TAB_USER, VOICE_USER, SHOPPING_USER]),
                    class_thresholds: per_class_thresholds.to_vec(),
                    ..Default::default()
                },
            )),
            ..Default::default()
        }),
        predicted_result_ttl: Some(multi_class_ttl()),
        ..Default::default()
    }
}

fn multi_class_ttl() -> PredictedResultTTL {
    PredictedResultTTL {
        top_label_to_ttl_map: ttl_map(&[
            (SHARE_USER, SHARE_USER_TTL),
            (NEW_TAB_USER, NEW_TAB_USER_TTL),
            (VOICE_USER, VOICE_USER_TTL),
            (SHOPPING_USER, SHOPPING_USER_TTL),
        ]),
        default_ttl: Some(DEFAULT_TTL),
        time_unit: Some(TimeUnit::DAY),
        ..Default::default()
    }
}

/// `GetTestOutputConfigForBinnedClassifier`.
fn output_config_for_binned_classifier() -> OutputConfig {
    let bin = |min_range: f32, label: &str| Predictor_BinnedClassifier_Bin {
        min_range: Some(min_range),
        label: Some(label.to_string()),
        ..Default::default()
    };
    OutputConfig {
        predictor: Some(Predictor {
            PredictorType: Some(Predictor_PredictorTypeOneof::BinnedClassifier(
                Predictor_BinnedClassifier {
                    bins: vec![
                        bin(0.2, LOW_USED),
                        bin(0.3, MEDIUM_USED),
                        bin(0.5, HIGH_USED),
                    ],
                    underflow_label: Some(UNDERFLOW_LABEL.to_string()),
                    ..Default::default()
                },
            )),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `GetTestOutputConfigForGenericClassifier`.
fn output_config_for_generic_classifier() -> OutputConfig {
    OutputConfig {
        predictor: Some(Predictor {
            PredictorType: Some(Predictor_PredictorTypeOneof::GenericPredictor(
                Predictor_GenericPredictor {
                    output_labels: strings(&["Output1", "Output2", "Output3"]),
                    ..Default::default()
                },
            )),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The prediction result of `scores` for `output_config`, as the C++
/// `metadata_utils::CreatePredictionResult` makes it.
fn prediction_result(scores: &[f32], output_config: &OutputConfig) -> PredictionResult {
    create_prediction_result(scores, output_config, time_now(), 1)
}

/// The predictor of `pred_result`, for the tests that change it.
fn predictor_mut(pred_result: &mut PredictionResult) -> &mut Predictor {
    pred_result
        .output_config
        .as_mut()
        .and_then(|config| config.predictor.as_mut())
        .expect("the test result has a predictor")
}

#[test]
fn binary_classifier_score_greater_than_threshold() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(&[0.6], &output_config_for_binary_classifier());
    let selected_label = post_processor.get_classifier_results(&prediction_result);
    assert_eq!(selected_label, strings(&[SHOW_SHARE]));
    assert_eq!(post_processor.get_index_of_top_label(&prediction_result), 1);
}

#[test]
fn binary_classifier_score_greater_equal_to_threshold() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(&[0.5], &output_config_for_binary_classifier());
    let selected_label = post_processor.get_classifier_results(&prediction_result);
    assert_eq!(selected_label, strings(&[SHOW_SHARE]));
    assert_eq!(post_processor.get_index_of_top_label(&prediction_result), 1);
}

#[test]
fn binary_classifier_score_greater_less_than_threshold() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(&[0.4], &output_config_for_binary_classifier());
    let selected_label = post_processor.get_classifier_results(&prediction_result);
    assert_eq!(selected_label, strings(&[NOT_SHOW_SHARE]));
    assert_eq!(post_processor.get_index_of_top_label(&prediction_result), 0);
}

#[test]
fn multi_class_classifier_with_top_k_less_than_elements() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(
        &[0.5, 0.2, 0.4, 0.7],
        &output_config_for_multi_class_classifier(2, None),
    );
    let top_k_labels = post_processor.get_classifier_results(&prediction_result);
    assert_eq!(top_k_labels, strings(&[SHOPPING_USER, SHARE_USER]));
    assert_eq!(post_processor.get_index_of_top_label(&prediction_result), 3);
}

#[test]
fn multi_class_classifier_with_top_k_equal_to_elements() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(
        &[0.5, 0.2, 0.4, 0.7],
        &output_config_for_multi_class_classifier(4, None),
    );
    let top_k_labels = post_processor.get_classifier_results(&prediction_result);
    assert_eq!(
        top_k_labels,
        strings(&[SHOPPING_USER, SHARE_USER, VOICE_USER, NEW_TAB_USER])
    );
    assert_eq!(post_processor.get_index_of_top_label(&prediction_result), 3);
}

#[test]
fn multi_class_classifier_with_threshold_between_model_result() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(
        &[0.5, 0.2, 0.4, 0.7],
        &output_config_for_multi_class_classifier(4, Some(0.4)),
    );
    let top_k_labels = post_processor.get_classifier_results(&prediction_result);
    assert_eq!(
        top_k_labels,
        strings(&[SHOPPING_USER, SHARE_USER, VOICE_USER])
    );
    assert_eq!(post_processor.get_index_of_top_label(&prediction_result), 3);
}

#[test]
fn multi_class_classifier_with_threshold_greater_than_model_result() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(
        &[0.5, 0.2, 0.4, 0.7],
        &output_config_for_multi_class_classifier(4, Some(0.8)),
    );
    let top_k_labels = post_processor.get_classifier_results(&prediction_result);
    assert!(top_k_labels.is_empty());
    assert_eq!(
        post_processor.get_index_of_top_label(&prediction_result),
        -1
    );
}

#[test]
fn multi_class_classifier_with_threshold_lesser_than_model_result() {
    let post_processor = PostProcessor::new();
    let top_k_labels = post_processor.get_classifier_results(&prediction_result(
        &[0.5, 0.2, 0.4, 0.7],
        &output_config_for_multi_class_classifier(2, Some(0.1)),
    ));
    assert_eq!(top_k_labels, strings(&[SHOPPING_USER, SHARE_USER]));
}

#[test]
fn multi_class_classifier_with_per_class_thresholds() {
    let post_processor = PostProcessor::new();
    // Set a different threshold for each class:
    // SHARE_USER = 0.1, NEW_TAB_USER = 0.2, VOICE_USER = 0.7, SHOPPING_USER = 0.9.
    let per_class_thresholds = [0.1f32, 0.2, 0.7, 0.9];
    // Scores: SHARE_USER = 0.5 (above 0.1, included), NEW_TAB_USER = 0.2 (equal
    // to 0.2, included), VOICE_USER = 0.4 (below 0.7, excluded), SHOPPING_USER
    // = 0.7 (below 0.9, excluded).
    let top_k_labels = post_processor.get_classifier_results(&prediction_result(
        &[0.5, 0.2, 0.4, 0.7],
        &output_config_for_multi_class_classifier_with_thresholds(4, &per_class_thresholds),
    ));
    // The labels at or above their threshold, sorted by score.
    assert_eq!(top_k_labels, strings(&[SHARE_USER, NEW_TAB_USER]));
}

#[test]
fn binned_classifier_score_greater_than_high_user_threshold() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(&[0.6], &output_config_for_binned_classifier());
    let winning_label = post_processor.get_classifier_results(&prediction_result);
    assert_eq!(winning_label, strings(&[HIGH_USED]));
    assert_eq!(post_processor.get_index_of_top_label(&prediction_result), 2);
}

#[test]
fn binned_classifier_score_greater_than_medium_user_threshold() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(&[0.4], &output_config_for_binned_classifier());
    let winning_label = post_processor.get_classifier_results(&prediction_result);
    assert_eq!(winning_label, strings(&[MEDIUM_USED]));
    assert_eq!(post_processor.get_index_of_top_label(&prediction_result), 1);
}

#[test]
fn binned_classifier_score_greater_than_low_user_threshold() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(&[0.24], &output_config_for_binned_classifier());
    let winning_label = post_processor.get_classifier_results(&prediction_result);
    assert_eq!(winning_label, strings(&[LOW_USED]));
    assert_eq!(post_processor.get_index_of_top_label(&prediction_result), 0);
}

#[test]
fn binned_classifier_score_equal_to_low_user_threshold() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(&[0.2], &output_config_for_binned_classifier());
    let winning_label = post_processor.get_classifier_results(&prediction_result);
    assert_eq!(winning_label, strings(&[LOW_USED]));
    assert_eq!(post_processor.get_index_of_top_label(&prediction_result), 0);
}

#[test]
fn binned_classifier_score_less_than_low_user_threshold() {
    let post_processor = PostProcessor::new();
    let prediction_result = prediction_result(&[0.1], &output_config_for_binned_classifier());
    let winning_label = post_processor.get_classifier_results(&prediction_result);
    assert_eq!(winning_label, strings(&[UNDERFLOW_LABEL]));
    assert_eq!(
        post_processor.get_index_of_top_label(&prediction_result),
        -1
    );
}

#[test]
fn get_post_processed_classification_result_with_empty_pred_result() {
    let post_processor = PostProcessor::new();
    let pred_result = PredictionResult::default();
    let classification_result = post_processor
        .get_post_processed_classification_result(&pred_result, PredictionStatus::Failed);
    assert_eq!(classification_result.status, PredictionStatus::Failed);
    assert!(classification_result.ordered_labels.is_empty());
    assert_eq!(post_processor.get_index_of_top_label(&pred_result), -2);
}

#[test]
fn get_post_processed_classification_result_with_non_empty_pred_result() {
    let post_processor = PostProcessor::new();
    let pred_result = prediction_result(
        &[0.5, 0.2, 0.4, 0.7],
        &output_config_for_multi_class_classifier(2, None),
    );
    let classification_result = post_processor
        .get_post_processed_classification_result(&pred_result, PredictionStatus::Succeeded);
    assert_eq!(classification_result.status, PredictionStatus::Succeeded);
    assert_eq!(
        classification_result.ordered_labels,
        strings(&[SHOPPING_USER, SHARE_USER])
    );
}

#[test]
fn get_ttl_when_label_ttl_present_in_map() {
    let post_processor = PostProcessor::new();
    let pred_result = prediction_result(&[0.5], &output_config_for_binary_classifier());
    // SHOW_SHARE is selected based on the score.
    assert_eq!(
        post_processor.get_ttl_for_predicted_result(&pred_result),
        TimeDelta::from_days(1).mul(SHOW_SHARE_TTL as i64)
    );
}

#[test]
fn get_ttl_when_label_ttl_not_present_in_map() {
    let post_processor = PostProcessor::new();
    let pred_result = prediction_result(&[0.1], &output_config_for_binary_classifier());
    // NOT_SHOW_SHARE is selected based on the score.
    assert_eq!(
        post_processor.get_ttl_for_predicted_result(&pred_result),
        TimeDelta::from_days(1).mul(DEFAULT_TTL as i64)
    );
}

#[test]
fn get_ttl_for_multi_class_with_no_labels() {
    let post_processor = PostProcessor::new();
    let pred_result = prediction_result(
        &[0.0, 0.0, 0.0, 0.0],
        &output_config_for_multi_class_classifier(2, Some(0.5)),
    );
    assert_eq!(
        post_processor.get_ttl_for_predicted_result(&pred_result),
        TimeDelta::from_days(1).mul(DEFAULT_TTL as i64)
    );
}

#[test]
fn get_raw_result() {
    let pred_result = prediction_result(&[0.1, 0.2, 0.3], &output_config_for_generic_classifier());
    let result: RawResult =
        PostProcessor::new().get_raw_result(&pred_result, PredictionStatus::Succeeded);
    assert_eq!(result.result, pred_result);
    assert_eq!(result.status, PredictionStatus::Succeeded);
    assert!((result.get_result_for_label("Output1").unwrap_or(f32::NAN) - 0.1).abs() < 0.001);

    let all_results = result.get_all_results();
    assert_eq!(all_results.len(), 3);
    assert!((all_results["Output2"] - 0.2).abs() < 0.001);
}

#[test]
fn get_raw_result_for_multiclass_classifier() {
    let pred_result = prediction_result(
        &[1.0, 3.0, 5.0, 7.0],
        &output_config_for_multi_class_classifier(2, Some(0.5)),
    );
    let result = PostProcessor::new().get_raw_result(&pred_result, PredictionStatus::Succeeded);
    assert_eq!(result.status, PredictionStatus::Succeeded);
    assert!((result.get_result_for_label(VOICE_USER).unwrap_or(f32::NAN) - 5.0).abs() < 0.001);

    let all_results = result.get_all_results();
    assert_eq!(all_results.len(), 4);
    assert!((all_results[SHARE_USER] - 1.0).abs() < 0.001);
    assert!((all_results[NEW_TAB_USER] - 3.0).abs() < 0.001);
}

#[test]
fn get_raw_result_for_binary_classifier_returns_positive_score() {
    // A score below the classifier threshold is still returned as-is, so
    // callers can apply their own cutoff.
    let pred_result = prediction_result(&[0.3], &output_config_for_binary_classifier());
    let result = PostProcessor::new().get_raw_result(&pred_result, PredictionStatus::Succeeded);
    assert_eq!(result.status, PredictionStatus::Succeeded);

    let positive_score = result.get_result_for_label(SHOW_SHARE);
    assert!(positive_score.is_some());
    assert!((positive_score.unwrap_or(f32::NAN) - 0.3).abs() < 0.001);
    assert!(result.get_result_for_label(NOT_SHOW_SHARE).is_none());

    let all_results = result.get_all_results();
    assert_eq!(all_results.len(), 1);
    assert!((all_results[SHOW_SHARE] - 0.3).abs() < 0.001);
    assert!(result.to_debug_string().contains(SHOW_SHARE));
}

#[test]
fn get_raw_result_for_binary_classifier_without_score_is_empty() {
    let pred_result = prediction_result(&[], &output_config_for_binary_classifier());
    let result = PostProcessor::new().get_raw_result(&pred_result, PredictionStatus::Succeeded);
    assert!(result.get_result_for_label(SHOW_SHARE).is_none());
    assert!(result.get_all_results().is_empty());
}

#[test]
fn is_classification_model() {
    let pred_result1 = prediction_result(&[0.1, 0.2, 0.3], &output_config_for_generic_classifier());
    assert!(!PostProcessor::is_classification_result(&pred_result1));

    let pred_result2 = prediction_result(
        &[0.0, 0.0, 0.0, 0.0],
        &output_config_for_multi_class_classifier(2, Some(0.5)),
    );
    assert!(PostProcessor::is_classification_result(&pred_result2));
}

#[test]
fn binary_config_missing_label() {
    let mut pred_result =
        prediction_result(&[0.1, 0.2, 0.3], &output_config_for_binary_classifier());
    if let Some(Predictor_PredictorTypeOneof::BinaryClassifier(binary_classifier)) =
        &mut predictor_mut(&mut pred_result).PredictorType
    {
        binary_classifier.negative_label = None;
    }
    let result = PostProcessor::new()
        .get_post_processed_classification_result(&pred_result, PredictionStatus::Succeeded);
    assert_eq!(result.status, PredictionStatus::Failed);
    assert!(result.ordered_labels.is_empty());
}

#[test]
fn multi_class_classifier_missing_labels() {
    let mut pred_result = prediction_result(
        &[0.0, 0.0, 0.0, 0.0],
        &output_config_for_multi_class_classifier(2, Some(0.5)),
    );
    if let Some(Predictor_PredictorTypeOneof::MultiClassClassifier(multi_class)) =
        &mut predictor_mut(&mut pred_result).PredictorType
    {
        multi_class.class_labels.clear();
    }
    let result = PostProcessor::new()
        .get_post_processed_classification_result(&pred_result, PredictionStatus::Succeeded);
    assert_eq!(result.status, PredictionStatus::Failed);
    assert!(result.ordered_labels.is_empty());
}

#[test]
fn multi_class_classifier_extra_score() {
    // Five model scores, but four labels.
    let pred_result = prediction_result(
        &[0.0, 0.0, 0.0, 0.0, 0.0],
        &output_config_for_multi_class_classifier(2, Some(0.5)),
    );
    let result = PostProcessor::new()
        .get_post_processed_classification_result(&pred_result, PredictionStatus::Succeeded);
    assert_eq!(result.status, PredictionStatus::Failed);
    assert!(result.ordered_labels.is_empty());
}

#[test]
fn binned_classifier() {
    let mut pred_result = prediction_result(&[0.6], &output_config_for_binned_classifier());
    // Set a wrong sorting order for the bin min_range values.
    if let Some(Predictor_PredictorTypeOneof::BinnedClassifier(binned)) =
        &mut predictor_mut(&mut pred_result).PredictorType
    {
        binned.bins[0].min_range = Some(100.0);
    }
    let result: ClassificationResult = PostProcessor::new()
        .get_post_processed_classification_result(&pred_result, PredictionStatus::Succeeded);
    assert_eq!(result.status, PredictionStatus::Failed);
    assert!(result.ordered_labels.is_empty());
}
