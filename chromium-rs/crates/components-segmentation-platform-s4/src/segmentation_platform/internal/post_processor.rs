// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/post_processor/post_processor.{h,cc}`.
//!
//! `LOG(ERROR)` is not ported: chromium-base leaves logging out.

use std::collections::BTreeMap;

use chromium_base::time::TimeDelta;
use chromium_proto::components::segmentation_platform::public::proto::output_config::{
    Predictor, Predictor_BinaryClassifier, Predictor_BinnedClassifier,
    Predictor_MultiClassClassifier, Predictor_PredictorTypeOneof,
};
use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
    convert_to_time_delta, validate_output_config, ValidationResult,
};

use crate::segmentation_platform::public::result::{
    AnnotatedNumericResult, ClassificationResult, PredictionStatus, RawResult,
};

/// `kInvalidResult`: returned for every kind of invalid case.
const INVALID_RESULT: i32 = -2;
/// `kNoWinningLabel`: the multi-class classifier has no winning label.
const NO_WINNING_LABEL: i32 = -1;
/// `kUnderflowBinIndex`: the binned classifier has the underflow label.
const UNDERFLOW_BIN_INDEX: i32 = -1;

/// `IsValidResult`.
fn is_valid_result(prediction_result: &PredictionResult) -> bool {
    if validate_output_config(prediction_result.output_config())
        != ValidationResult::ValidationSuccess
    {
        return false;
    }

    let mut output_length: usize = 1;
    let predictor = prediction_result.output_config().predictor();
    if predictor.has_multi_class_classifier() {
        let multi_class = predictor.multi_class_classifier();
        output_length = multi_class.class_labels.len();
        let threshold_count = multi_class.class_thresholds.len();
        if threshold_count > 0 && output_length != threshold_count {
            return false;
        }
    }
    if predictor.has_generic_predictor() {
        output_length = predictor.generic_predictor().output_labels.len();
    }

    !prediction_result.result.is_empty()
        && prediction_result.has_output_config()
        && prediction_result.result.len() == output_length
}

/// `IsScoreBelowMultiClassThreshold`: uses the threshold of the class when
/// there are per-class thresholds, else the single threshold.
fn is_score_below_multi_class_threshold(
    multi_class_classifier: &Predictor_MultiClassClassifier,
    class_score: f32,
    class_index: usize,
) -> bool {
    if !multi_class_classifier.class_thresholds.is_empty() {
        // The caller checked that there is one threshold per class.
        let threshold = multi_class_classifier
            .class_thresholds
            .get(class_index)
            .copied()
            .unwrap_or_default();
        class_score < threshold
    } else {
        class_score < multi_class_classifier.threshold()
    }
}

/// `PostProcessor`: handles the post processing of model evaluation results.
/// The result is given to the client based on the predictor that the client
/// supplied in the config.
#[derive(Debug, Default)]
pub struct PostProcessor;

impl PostProcessor {
    /// `PostProcessor()`.
    pub fn new() -> Self {
        PostProcessor
    }

    /// `IsClassificationResult`: true for a binary, multi-class or binned
    /// classifier.
    pub fn is_classification_result(prediction_result: &PredictionResult) -> bool {
        let predictor = prediction_result.output_config().predictor();
        matches!(
            predictor.PredictorType,
            Some(Predictor_PredictorTypeOneof::BinaryClassifier(_))
                | Some(Predictor_PredictorTypeOneof::MultiClassClassifier(_))
                | Some(Predictor_PredictorTypeOneof::BinnedClassifier(_))
        )
    }

    /// `GetClassifierResults`: the ordered output labels for the classifier in
    /// the output config. Empty when the result is not valid. A predictor that
    /// is not a classifier also gives an empty list (C++ `NOTREACHED`).
    pub fn get_classifier_results(&self, prediction_result: &PredictionResult) -> Vec<String> {
        if !is_valid_result(prediction_result) {
            return Vec::new();
        }

        let model_scores = &prediction_result.result;
        let predictor = prediction_result.output_config().predictor();
        match &predictor.PredictorType {
            Some(Predictor_PredictorTypeOneof::BinaryClassifier(binary_classifier)) => {
                Self::get_binary_classifier_results(model_scores, binary_classifier)
            }
            Some(Predictor_PredictorTypeOneof::MultiClassClassifier(multi_class_classifier)) => {
                Self::get_multi_class_classifier_results(model_scores, multi_class_classifier)
            }
            Some(Predictor_PredictorTypeOneof::BinnedClassifier(binned_classifier)) => {
                Self::get_binned_classifier_results(model_scores, binned_classifier)
            }
            _ => Vec::new(),
        }
    }

    /// `GetBinaryClassifierResults`. The C++ `DCHECK` that there is one score
    /// is checked with `first()`: with no score, there is no label.
    fn get_binary_classifier_results(
        model_scores: &[f32],
        binary_classifier: &Predictor_BinaryClassifier,
    ) -> Vec<String> {
        let score = match model_scores.first() {
            Some(score) => *score,
            None => return Vec::new(),
        };
        let winning_label = if score >= binary_classifier.threshold() {
            binary_classifier.positive_label()
        } else {
            binary_classifier.negative_label()
        };
        vec![winning_label.to_string()]
    }

    /// `GetMultiClassClassifierResults`. The C++ `CHECK`s are `assert!`s: the
    /// caller has checked that the result is valid.
    ///
    /// # Panics
    ///
    /// Panics if the classifier has both a threshold and per-class thresholds,
    /// or if the per-class thresholds are not one per score.
    fn get_multi_class_classifier_results(
        model_scores: &[f32],
        multi_class_classifier: &Predictor_MultiClassClassifier,
    ) -> Vec<String> {
        assert!(
            !(multi_class_classifier.has_threshold()
                && !multi_class_classifier.class_thresholds.is_empty()),
            "threshold and class_thresholds can't be both set at the same time"
        );
        if !multi_class_classifier.class_thresholds.is_empty() {
            assert_eq!(
                model_scores.len(),
                multi_class_classifier.class_thresholds.len()
            );
        }

        let mut labeled_results: Vec<(String, f32)> = Vec::new();
        for (index, score) in model_scores.iter().enumerate() {
            if !is_score_below_multi_class_threshold(multi_class_classifier, *score, index) {
                let label = multi_class_classifier
                    .class_labels
                    .get(index)
                    .cloned()
                    .unwrap_or_default();
                labeled_results.push((label, *score));
            }
        }

        // Sort the labels in descending order of score. The sort is stable,
        // like `std::stable_sort`. An insertion sort is used. It does not
        // panic on NaN scores, whose order is not specified.
        for i in 1..labeled_results.len() {
            let mut j = i;
            while j > 0 && labeled_results[j].1 > labeled_results[j - 1].1 {
                labeled_results.swap(j, j - 1);
                j -= 1;
            }
        }

        let elements_to_return = multi_class_classifier
            .top_k_outputs()
            .min(labeled_results.len() as i64)
            .max(0) as usize;
        labeled_results
            .into_iter()
            .take(elements_to_return)
            .map(|(label, _)| label)
            .collect()
    }

    /// `GetBinnedClassifierResults`. The label is the last bin whose minimum
    /// range the score reaches, or the underflow label.
    fn get_binned_classifier_results(
        model_scores: &[f32],
        binned_classifier: &Predictor_BinnedClassifier,
    ) -> Vec<String> {
        let score = match model_scores.first() {
            Some(score) => *score,
            None => return Vec::new(),
        };
        let mut winning_bin_label = binned_classifier.underflow_label().to_string();
        for bin in &binned_classifier.bins {
            if score >= bin.min_range() {
                winning_bin_label = bin.label().to_string();
            }
        }
        vec![winning_bin_label]
    }

    /// `GetPostProcessedClassificationResult`.
    pub fn get_post_processed_classification_result(
        &self,
        prediction_result: &PredictionResult,
        mut status: PredictionStatus,
    ) -> ClassificationResult {
        if !is_valid_result(prediction_result) {
            // The post processing failed, mark the result as a failure for the
            // clients.
            if status == PredictionStatus::Succeeded {
                status = PredictionStatus::Failed;
            }
            return ClassificationResult::new(status);
        }

        let mut classification_result = ClassificationResult::new(status);
        classification_result.ordered_labels = self.get_classifier_results(prediction_result);
        classification_result
    }

    /// `GetIndexOfTopLabel`: the index of the winning label, as metrics
    /// collection uses it. For a binary classifier: 0 for false and 1 for
    /// true. For a binned classifier: -1 for the underflow label, else the
    /// index of the bin. For a multi-class classifier: -1 with no winning
    /// label, else the index of the label. -2 for every invalid case.
    pub fn get_index_of_top_label(&self, prediction_result: &PredictionResult) -> i32 {
        if !is_valid_result(prediction_result) {
            return INVALID_RESULT;
        }

        let result_labels = self.get_classifier_results(prediction_result);
        let top_label = match result_labels.first() {
            Some(label) => label,
            None => return NO_WINNING_LABEL,
        };

        let predictor: &Predictor = prediction_result.output_config().predictor();
        match &predictor.PredictorType {
            Some(Predictor_PredictorTypeOneof::BinaryClassifier(binary_classifier)) => {
                let bool_result = top_label == binary_classifier.positive_label();
                i32::from(bool_result)
            }
            Some(Predictor_PredictorTypeOneof::MultiClassClassifier(multi_class_classifier)) => {
                // A winning label is always one of the classes, so the C++
                // `NOTREACHED` is not reached for a valid result.
                multi_class_classifier
                    .class_labels
                    .iter()
                    .position(|label| label == top_label)
                    .and_then(|index| i32::try_from(index).ok())
                    .unwrap_or(INVALID_RESULT)
            }
            Some(Predictor_PredictorTypeOneof::BinnedClassifier(binned_classifier)) => {
                if top_label == binned_classifier.underflow_label() {
                    return UNDERFLOW_BIN_INDEX;
                }
                binned_classifier
                    .bins
                    .iter()
                    .position(|bin| top_label == bin.label())
                    .and_then(|index| i32::try_from(index).ok())
                    .unwrap_or(INVALID_RESULT)
            }
            _ => INVALID_RESULT,
        }
    }

    /// `GetTTLForPredictedResult`: the time to live of the top label of the
    /// result, or of the default when the label has no time to live. Zero
    /// when the output config has no `predicted_result_ttl`.
    pub fn get_ttl_for_predicted_result(&self, prediction_result: &PredictionResult) -> TimeDelta {
        if prediction_result.result.is_empty() || !prediction_result.has_output_config() {
            return TimeDelta::ZERO;
        }

        let mut ordered_labels: Vec<String> = Vec::new();
        if Self::is_classification_result(prediction_result) {
            ordered_labels = self.get_classifier_results(prediction_result);
        }

        let output_config = prediction_result.output_config();
        if !output_config.has_predicted_result_ttl() {
            // The C++ code logs an error here.
            return TimeDelta::ZERO;
        }
        let predicted_result_ttl = output_config.predicted_result_ttl();
        let top_label_to_ttl_map: &BTreeMap<String, u64> =
            &predicted_result_ttl.top_label_to_ttl_map;
        let default_ttl = predicted_result_ttl.default_ttl();
        let time_unit = predicted_result_ttl.time_unit();

        // The C++ code converts the `uint64_t` TTL to an `int64_t` without a
        // clamp. Here a value above `i64::MAX` is clamped to it, and the
        // product saturates.
        let unit = convert_to_time_delta(time_unit);
        match ordered_labels.first() {
            None => {
                let default = i64::try_from(default_ttl).unwrap_or(i64::MAX);
                unit.mul(default)
            }
            Some(top_label) => {
                let ttl_to_use = match top_label_to_ttl_map.get(top_label) {
                    Some(ttl) => *ttl,
                    None => default_ttl,
                };
                let ttl_to_use = i64::try_from(ttl_to_use).unwrap_or(i64::MAX);
                unit.mul(ttl_to_use)
            }
        }
    }

    /// `GetRawResult`: the result as a [`RawResult`]. A result that did not
    /// succeed keeps its status and has no result. A result that is not valid
    /// is a failure.
    pub fn get_raw_result(
        &self,
        prediction_result: &PredictionResult,
        status: PredictionStatus,
    ) -> RawResult {
        if status != PredictionStatus::Succeeded {
            return AnnotatedNumericResult::new(status);
        }
        if !is_valid_result(prediction_result) {
            return AnnotatedNumericResult::new(PredictionStatus::Failed);
        }
        let mut result = AnnotatedNumericResult::new(status);
        result.result = prediction_result.clone();
        result
    }
}

#[cfg(test)]
mod tests;
