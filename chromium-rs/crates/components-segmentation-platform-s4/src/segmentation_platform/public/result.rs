// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/result.{h,cc}`.
//!
//! The C++ `DCHECK`s that the result count matches the label count are
//! `debug_assert!`s. Where the C++ reads past the end of a list (`at()`), the
//! Rust returns `None` for that value instead of stopping. See the crate
//! documentation.

use std::collections::BTreeMap;

use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use components_segmentation_platform_s1::public::trigger::TrainingRequestId;

use crate::segmentation_platform::internal::logging::format_float_like_ostream;

/// `PredictionStatus`: the status of a prediction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PredictionStatus {
    /// `kNotReady`.
    NotReady = 0,
    /// `kFailed`.
    Failed = 1,
    /// `kSucceeded`.
    Succeeded = 2,
}

/// `StatusToString`.
fn status_to_string(status: PredictionStatus) -> &'static str {
    match status {
        PredictionStatus::NotReady => "Not ready",
        PredictionStatus::Failed => "Failed",
        PredictionStatus::Succeeded => "Succeeded",
    }
}

/// `ClassificationResult`: the result when the predictor of the output config
/// is a binary, multi-class or binned classifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassificationResult {
    /// Error codes such as model failed or insufficient data collection.
    pub status: PredictionStatus,
    /// The labels in descending order of the result from model evaluation.
    /// For a binary classifier, it is either the positive or the negative
    /// label. For a multi-class classifier, it is the `top_k_outputs` labels
    /// with the highest scores. For a binned classifier, it is the label of
    /// the bin where the score lies.
    pub ordered_labels: Vec<String>,
    /// The request ID used for identifying a specific training data input.
    /// Zero if no training data was uploaded for that execution.
    pub request_id: TrainingRequestId,
}

impl ClassificationResult {
    /// `ClassificationResult(PredictionStatus)`.
    pub fn new(status: PredictionStatus) -> Self {
        ClassificationResult {
            status,
            ordered_labels: Vec::new(),
            request_id: TrainingRequestId::default(),
        }
    }

    /// `ToDebugString`: the status, then each label with its index.
    pub fn to_debug_string(&self) -> String {
        let mut debug_string = format!("Status: {}", status_to_string(self.status));
        for (i, label) in self.ordered_labels.iter().enumerate() {
            debug_string.push_str(&format!(" output {}: {}", i, label));
        }
        debug_string
    }
}

/// `AnnotatedNumericResult`: the result of a TFLite model or of the default
/// heuristic, with the labels of its output config.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnotatedNumericResult {
    /// Error codes such as model failed or insufficient data collection.
    pub status: PredictionStatus,
    /// The result from the model.
    pub result: PredictionResult,
    /// The request ID used for identifying a specific training data input.
    /// Zero if no training data was uploaded for that execution.
    pub request_id: TrainingRequestId,
}

impl AnnotatedNumericResult {
    /// `AnnotatedNumericResult(PredictionStatus)`.
    pub fn new(status: PredictionStatus) -> Self {
        AnnotatedNumericResult {
            status,
            result: PredictionResult::default(),
            request_id: TrainingRequestId::default(),
        }
    }

    /// `GetResultForLabel`: the score for `label`. Supports the generic
    /// predictor, multi-class classifier and binary classifier output configs.
    /// A binary classifier only has a score for its positive label. `None` if
    /// the result failed or the label is not in the output config.
    pub fn get_result_for_label(&self, label: &str) -> Option<f32> {
        if self.status != PredictionStatus::Succeeded {
            return None;
        }
        let predictor = self.result.output_config().predictor();
        if predictor.has_generic_predictor() {
            let labels = &predictor.generic_predictor().output_labels;
            debug_assert_eq!(self.result.result.len(), labels.len());
            return self.score_for_index_of(labels, label);
        } else if predictor.has_multi_class_classifier() {
            let labels = &predictor.multi_class_classifier().class_labels;
            debug_assert_eq!(self.result.result.len(), labels.len());
            return self.score_for_index_of(labels, label);
        } else if predictor.has_binary_classifier() {
            // A binary classifier has a single output: the score for its
            // positive label.
            if self.result.result.len() == 1
                && predictor.binary_classifier().positive_label() == label
            {
                return self.result.result.first().copied();
            }
        }
        None
    }

    /// The score at the first index of `labels` that equals `label`.
    fn score_for_index_of(&self, labels: &[String], label: &str) -> Option<f32> {
        let index = labels.iter().position(|candidate| candidate == label)?;
        self.result.result.get(index).copied()
    }

    /// `GetAllResults`: a score for each output label, for the same output
    /// configs as [`AnnotatedNumericResult::get_result_for_label`]. A repeated
    /// label keeps the last score, as `flat_map` assignment does.
    pub fn get_all_results(&self) -> BTreeMap<String, f32> {
        let mut all_results = BTreeMap::new();
        let predictor = self.result.output_config().predictor();
        if predictor.has_generic_predictor() {
            self.insert_scores(
                &predictor.generic_predictor().output_labels,
                &mut all_results,
            );
        } else if predictor.has_multi_class_classifier() {
            self.insert_scores(
                &predictor.multi_class_classifier().class_labels,
                &mut all_results,
            );
        } else if predictor.has_binary_classifier()
            && self.status == PredictionStatus::Succeeded
            && self.result.result.len() == 1
        {
            all_results.insert(
                predictor.binary_classifier().positive_label().to_string(),
                self.result.result[0],
            );
        }
        all_results
    }

    /// Assigns each score to its label, for the labels that have a score.
    fn insert_scores(&self, labels: &[String], all_results: &mut BTreeMap<String, f32>) {
        for (label, score) in labels.iter().zip(self.result.result.iter()) {
            all_results.insert(label.clone(), *score);
        }
    }

    /// `ToDebugString`: the status, then each score with its label.
    pub fn to_debug_string(&self) -> String {
        let mut debug_string = format!("Status: {}", status_to_string(self.status));
        let predictor = self.result.output_config().predictor();
        for (i, score) in self.result.result.iter().enumerate() {
            let label: Option<&str> = if predictor.has_multi_class_classifier() {
                predictor
                    .multi_class_classifier()
                    .class_labels
                    .get(i)
                    .map(String::as_str)
            } else if predictor.has_generic_predictor() {
                predictor
                    .generic_predictor()
                    .output_labels
                    .get(i)
                    .map(String::as_str)
            } else if predictor.has_binary_classifier() && i == 0 {
                Some(predictor.binary_classifier().positive_label())
            } else {
                None
            };
            debug_string.push_str(&format!(
                " output {}: {}",
                label.unwrap_or(""),
                format_float_like_ostream(*score)
            ));
        }
        debug_string
    }
}

/// `ClassificationResultCallback`.
pub type ClassificationResultCallback = Box<dyn FnOnce(&ClassificationResult)>;

/// `AnnotatedNumericResultCallback`.
pub type AnnotatedNumericResultCallback = Box<dyn FnOnce(&AnnotatedNumericResult)>;

/// `RawResult`: the same as [`AnnotatedNumericResult`].
pub type RawResult = AnnotatedNumericResult;

/// `RawResultCallback`.
pub type RawResultCallback = Box<dyn FnOnce(&RawResult)>;

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::segmentation_platform::public::proto::output_config::{
        OutputConfig, Predictor, Predictor_BinaryClassifier, Predictor_GenericPredictor,
        Predictor_MultiClassClassifier, Predictor_PredictorTypeOneof,
    };

    fn binary_result(status: PredictionStatus, scores: Vec<f32>) -> AnnotatedNumericResult {
        let predictor = Predictor {
            PredictorType: Some(Predictor_PredictorTypeOneof::BinaryClassifier(
                Predictor_BinaryClassifier {
                    positive_label: Some("yes".to_string()),
                    negative_label: Some("no".to_string()),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        AnnotatedNumericResult {
            status,
            result: PredictionResult {
                result: scores,
                output_config: Some(OutputConfig {
                    predictor: Some(predictor),
                    ..Default::default()
                }),
                ..Default::default()
            },
            request_id: TrainingRequestId::default(),
        }
    }

    fn generic_result(scores: Vec<f32>, labels: &[&str]) -> AnnotatedNumericResult {
        let predictor = Predictor {
            PredictorType: Some(Predictor_PredictorTypeOneof::GenericPredictor(
                Predictor_GenericPredictor {
                    output_labels: labels.iter().map(|s| s.to_string()).collect(),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        AnnotatedNumericResult {
            status: PredictionStatus::Succeeded,
            result: PredictionResult {
                result: scores,
                output_config: Some(OutputConfig {
                    predictor: Some(predictor),
                    ..Default::default()
                }),
                ..Default::default()
            },
            request_id: TrainingRequestId::default(),
        }
    }

    fn multi_class_result(scores: Vec<f32>, labels: &[&str]) -> AnnotatedNumericResult {
        let predictor = Predictor {
            PredictorType: Some(Predictor_PredictorTypeOneof::MultiClassClassifier(
                Predictor_MultiClassClassifier {
                    class_labels: labels.iter().map(|s| s.to_string()).collect(),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        AnnotatedNumericResult {
            status: PredictionStatus::Succeeded,
            result: PredictionResult {
                result: scores,
                output_config: Some(OutputConfig {
                    predictor: Some(predictor),
                    ..Default::default()
                }),
                ..Default::default()
            },
            request_id: TrainingRequestId::default(),
        }
    }

    #[test]
    fn classification_result_debug_string() {
        let mut result = ClassificationResult::new(PredictionStatus::Succeeded);
        assert_eq!(result.to_debug_string(), "Status: Succeeded");
        result.ordered_labels = vec!["a".to_string(), "b".to_string()];
        assert_eq!(
            result.to_debug_string(),
            "Status: Succeeded output 0: a output 1: b"
        );
        assert_eq!(
            ClassificationResult::new(PredictionStatus::NotReady).to_debug_string(),
            "Status: Not ready"
        );
        assert_eq!(
            ClassificationResult::new(PredictionStatus::Failed).to_debug_string(),
            "Status: Failed"
        );
    }

    #[test]
    fn binary_result_for_label() {
        let result = binary_result(PredictionStatus::Succeeded, vec![0.75]);
        assert_eq!(result.get_result_for_label("yes"), Some(0.75));
        assert_eq!(result.get_result_for_label("no"), None);
        assert_eq!(result.get_all_results().get("yes"), Some(&0.75));
        assert_eq!(result.get_all_results().len(), 1);
    }

    #[test]
    fn failed_result_has_no_label_scores() {
        let result = binary_result(PredictionStatus::Failed, vec![0.75]);
        assert_eq!(result.get_result_for_label("yes"), None);
        assert!(result.get_all_results().is_empty());
    }

    #[test]
    fn generic_and_multi_class_results_by_label() {
        let generic = generic_result(vec![0.1, 0.9], &["low", "high"]);
        assert_eq!(generic.get_result_for_label("high"), Some(0.9));
        assert_eq!(generic.get_result_for_label("medium"), None);
        let all = generic.get_all_results();
        assert_eq!(all.get("low"), Some(&0.1));
        assert_eq!(all.get("high"), Some(&0.9));

        let multi = multi_class_result(vec![0.3, 0.6], &["a", "b"]);
        assert_eq!(multi.get_result_for_label("a"), Some(0.3));
        assert_eq!(
            multi.to_debug_string(),
            "Status: Succeeded output a: 0.3 output b: 0.6"
        );
    }

    #[test]
    fn binary_debug_string_uses_positive_label() {
        let result = binary_result(PredictionStatus::Succeeded, vec![0.5]);
        assert_eq!(
            result.to_debug_string(),
            "Status: Succeeded output yes: 0.5"
        );
    }

    #[test]
    fn scores_beyond_the_labels_are_not_labelled() {
        let result = multi_class_result(vec![0.3, 0.6, 0.9], &["a"]);
        assert_eq!(
            result.to_debug_string(),
            "Status: Succeeded output a: 0.3 output : 0.6 output : 0.9"
        );
    }
}
