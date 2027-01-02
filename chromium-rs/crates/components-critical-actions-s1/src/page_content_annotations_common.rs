// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/page_content_annotations_common.h`
//! and `.cc`.

use std::fmt;

use chromium_base::feature::FeatureList;
use chromium_base::value::{double_to_string, Dict, Value};
use components_optimization_guide_s16::noisy_metrics_recorder::{
    DefaultNoisyMetricsRecorder, NoisyMetricsRecorder,
};
use components_page_content_annotations_s1::page_content_annotations_features::{
    noise_probability_for_rappor_metrics, num_bits_for_rappor_metrics,
};

use crate::page_content_annotation_type::{annotation_type_to_string, AnnotationType, Category};

/// `page_content_annotations::WeightedIdentifier`: an ID value with a weight.
#[derive(Clone, Debug)]
pub struct WeightedIdentifier {
    value: i32,
    /// In the range of [0.0, 1.0].
    weight: f64,
}

/// The tolerance of the comparison of weights.
const WEIGHT_TOLERANCE: f64 = 1e-6;

/// `BatchAnnotationCallback`: receives the results of a batch annotation. The
/// C++ `base::OnceCallback` is a boxed `FnOnce` here.
pub type BatchAnnotationCallback = Box<dyn FnOnce(&[BatchAnnotationResult])>;

impl WeightedIdentifier {
    /// `WeightedIdentifier(int32_t, double)`.
    pub fn new(value: i32, weight: f64) -> Self {
        debug_assert!(weight >= 0.0);
        debug_assert!(weight <= 1.0);
        Self { value, weight }
    }

    pub fn value(&self) -> i32 {
        self.value
    }

    pub fn weight(&self) -> f64 {
        self.weight
    }

    /// `AsValue()`: a dictionary with "value" and "weight".
    pub fn as_value(&self) -> Value {
        let mut wi = Dict::new();
        wi.insert("value".to_owned(), Value::Int(self.value));
        wi.insert("weight".to_owned(), Value::Double(self.weight));
        Value::Dict(wi)
    }
}

impl WeightedIdentifier {
    /// `ToString()`: the text of the `Display` impl.
    pub fn to_string_repr(&self) -> String {
        self.to_string()
    }
}

impl PartialEq for WeightedIdentifier {
    /// Weights are equal when they differ by at most `1e-6`.
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value && (self.weight - other.weight).abs() <= WEIGHT_TOLERANCE
    }
}

impl fmt::Display for WeightedIdentifier {
    /// `ToString()`: `WeightedIdentifier{value,weight}` with six decimals, as
    /// `%f`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WeightedIdentifier{{{},{:.6}}}", self.value, self.weight)
    }
}

/// `page_content_annotations::BatchAnnotationResult`: the result of one
/// execution, and its data.
#[derive(Clone, Debug, PartialEq)]
pub struct BatchAnnotationResult {
    input: String,
    annotation_type: AnnotationType,
    /// Output for visibility score annotations. Set only if the type matches and
    /// the execution was successful.
    visibility_score: Option<f64>,
}

impl BatchAnnotationResult {
    /// `ToString()`: the text of the `Display` impl.
    pub fn to_string_repr(&self) -> String {
        self.to_string()
    }

    /// The private default constructor of the C++.
    fn empty() -> Self {
        Self {
            input: String::new(),
            annotation_type: AnnotationType::Unknown,
            visibility_score: None,
        }
    }

    /// `CreateContentVisibilityResult`.
    pub fn create_content_visibility_result(input: &str, visibility_score: Option<f64>) -> Self {
        Self {
            input: input.to_owned(),
            annotation_type: AnnotationType::ContentVisibility,
            visibility_score,
        }
    }

    /// `CreateEmptyAnnotationsResult`: a result where the type and output are
    /// not set.
    pub fn create_empty_annotations_result(input: &str) -> Self {
        Self {
            input: input.to_owned(),
            ..Self::empty()
        }
    }

    /// `HasOutputForType()`: true if the output of the type is not `None`.
    pub fn has_output_for_type(&self) -> bool {
        match self.annotation_type {
            AnnotationType::CategoryClassifier
            | AnnotationType::DeprecatedTextEmbedding
            | AnnotationType::DeprecatedPageEntities
            | AnnotationType::Unknown => false,
            AnnotationType::ContentVisibility => self.visibility_score.is_some(),
        }
    }

    pub fn input(&self) -> &str {
        &self.input
    }

    pub fn annotation_type(&self) -> AnnotationType {
        self.annotation_type
    }

    pub fn visibility_score(&self) -> Option<f64> {
        self.visibility_score
    }

    /// `AsValue()`: "input", "type", and "visibility_score" when it is set.
    pub fn as_value(&self) -> Value {
        let mut result = Dict::new();
        result.insert("input".to_owned(), Value::String(self.input.clone()));
        result.insert(
            "type".to_owned(),
            Value::String(
                annotation_type_to_string(self.annotation_type)
                    .unwrap_or_default()
                    .to_owned(),
            ),
        );
        if let Some(score) = self.visibility_score {
            result.insert("visibility_score".to_owned(), Value::Double(score));
        }
        Value::Dict(result)
    }

    /// `ToJSON()`.
    pub fn to_json(&self) -> String {
        self.as_value().to_json()
    }
}

impl fmt::Display for BatchAnnotationResult {
    /// `ToString()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let output = match self.visibility_score {
            Some(score) => double_to_string(score),
            None => "nullopt".to_owned(),
        };
        write!(
            f,
            "BatchAnnotationResult{{\"{}\", type: {}, output: {}}}",
            self.input,
            annotation_type_to_string(self.annotation_type).unwrap_or_default(),
            output
        )
    }
}

/// `page_content_annotations::CreateEmptyBatchAnnotationResults`: one result per
/// input, with the type and output not set.
pub fn create_empty_batch_annotation_results(inputs: &[String]) -> Vec<BatchAnnotationResult> {
    inputs
        .iter()
        .map(|input| BatchAnnotationResult::create_empty_annotations_result(input))
        .collect()
}

/// `page_content_annotations::PageContentAnnotationsResult`: the result of one
/// page content annotation.
#[derive(Clone, Debug, PartialEq)]
pub struct PageContentAnnotationsResult {
    result: PageContentAnnotationsResultData,
}

/// The variant held by a [`PageContentAnnotationsResult`].
#[derive(Clone, Debug, PartialEq)]
enum PageContentAnnotationsResultData {
    ContentVisibilityScore(f32),
    Categories(Vec<Category>),
}

impl PageContentAnnotationsResult {
    /// `CreateContentVisibilityScoreResult`.
    pub fn create_content_visibility_score_result(score: f32) -> Self {
        Self {
            result: PageContentAnnotationsResultData::ContentVisibilityScore(score),
        }
    }

    /// `CreateCategoryResults`.
    pub fn create_category_results(categories: Vec<Category>) -> Self {
        Self {
            result: PageContentAnnotationsResultData::Categories(categories),
        }
    }

    /// `GetType()`.
    pub fn get_type(&self) -> AnnotationType {
        match self.result {
            PageContentAnnotationsResultData::ContentVisibilityScore(_) => {
                AnnotationType::ContentVisibility
            }
            PageContentAnnotationsResultData::Categories(_) => AnnotationType::CategoryClassifier,
        }
    }

    /// `GetContentVisibilityScore()`. `None` unless the type is
    /// `ContentVisibility`.
    pub fn get_content_visibility_score(&self) -> Option<f32> {
        match self.result {
            PageContentAnnotationsResultData::ContentVisibilityScore(score) => Some(score),
            _ => None,
        }
    }

    /// `GetCategoryResults()`. `None` unless the type is `CategoryClassifier`.
    pub fn get_category_results(&self) -> Option<&[Category]> {
        match &self.result {
            PageContentAnnotationsResultData::Categories(categories) => Some(categories),
            _ => None,
        }
    }
}

/// `GenerateRapporNoisedScore` with the given recorder. The input score must be
/// in the range [0, 1].
pub fn generate_rappor_noised_score_with(
    features: &FeatureList,
    recorder: &dyn NoisyMetricsRecorder,
    raw_score: f64,
) -> i64 {
    let int_score = (raw_score * 100.0).round() as i64;
    let bits = num_bits_for_rappor_metrics(features);
    let num_buckets = 2f64.powf(f64::from(bits)) as u32;
    debug_assert!(num_buckets > 0);
    let bucket_size = (100.0f64 / f64::from(num_buckets)) as f32;
    let bucketed_score = ((int_score as f32) / bucket_size).floor() as u32;
    debug_assert!(bucketed_score <= num_buckets);
    // The C++ passes the `int` to a `uint8_t` parameter, so the value is
    // truncated to 8 bits.
    let count_bits = bits as u8;
    let noisy_score = recorder.get_noisy_metric(
        noise_probability_for_rappor_metrics(features) as f32,
        bucketed_score.min(num_buckets.saturating_sub(1)),
        count_bits,
    );
    i64::from(noisy_score)
}

/// `GenerateRapporNoisedScore`, with the default noisy metrics recorder. The
/// input score must be in the range [0, 1].
pub fn generate_rappor_noised_score(features: &FeatureList, raw_score: f64) -> i64 {
    generate_rappor_noised_score_with(features, &DefaultNoisyMetricsRecorder, raw_score)
}
