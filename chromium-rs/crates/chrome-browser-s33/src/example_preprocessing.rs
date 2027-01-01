// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/power/ml/smart_dim/example_preprocessing.{h,cc}`.
//!
//! The protocol buffers `assist_ranker.RankerExample`, `Feature` and
//! `ExamplePreprocessorConfig` (`ranker_example.proto` and
//! `example_preprocessor.proto`) are not in `chromium-proto`, so they are
//! modelled here with the same fields. Every string is a `Vec<u8>`, since the
//! protobuf `bytes` fields and the C++ `std::string` keys can hold any bytes.
//! The helpers `SafeGetFeature` and `GetFeatureValueAsFloat` of
//! `ranker_example_util.cc` are written out as private functions, with the same
//! results.
//!
//! The C++ keeps the features in a protobuf map, whose order is not defined.
//! Here they are kept in a `BTreeMap`. The error codes are combined with `|`,
//! so the order of the features does not change the result.

use std::collections::BTreeMap;

/// `ExamplePreprocessor::PreprocessErrorCode`. The codes are combined with `|`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum PreprocessErrorCode {
    Success = 0,
    NoFeatureIndexFound = 1,
    NonbucketizableFeatureType = 2,
    InvalidFeatureType = 4,
    InvalidFeatureListIndex = 8,
    NonNormalizableFeatureType = 16,
    NonConvertibleToStringFeatureType = 32,
    NormalizerIsZero = 64,
}

/// The default name of the features that are missing from an example.
pub const MISSING_FEATURE_DEFAULT_NAME: &[u8] = b"_MissingFeature";
/// The default name of the vectorized features.
pub const VECTORIZED_FEATURE_DEFAULT_NAME: &[u8] = b"_VectorizedFeature";

/// `assist_ranker.Feature`. The oneof is `NotSet` when no field is set.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Feature {
    #[default]
    NotSet,
    Bool(bool),
    Float(f32),
    Int32(i32),
    String(Vec<u8>),
    StringList(Vec<Vec<u8>>),
    FloatList(Vec<f32>),
}

/// `assist_ranker.RankerExample`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RankerExample {
    pub features: BTreeMap<Vec<u8>, Feature>,
}

impl RankerExample {
    /// `clear_features()`.
    pub fn clear_features(&mut self) {
        self.features.clear();
    }
}

/// `ExamplePreprocessorConfig::Boundaries`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Boundaries {
    pub boundaries: Vec<f32>,
}

/// `assist_ranker.ExamplePreprocessorConfig`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExamplePreprocessorConfig {
    pub missing_features: Vec<Vec<u8>>,
    pub bucketizers: BTreeMap<Vec<u8>, Boundaries>,
    pub feature_indices: BTreeMap<Vec<u8>, i32>,
    pub normalizers: BTreeMap<Vec<u8>, f32>,
    pub convert_to_string_features: Vec<Vec<u8>>,
}

/// `SafeGetFeature`: the feature with the key, if there is one.
fn safe_get_feature(key: &[u8], example: &RankerExample) -> Option<Feature> {
    example.features.get(key).cloned()
}

/// `GetFeatureValueAsFloat`: a bool, int32 or float feature as a float.
fn get_feature_value_as_float(key: &[u8], example: &RankerExample) -> Option<f32> {
    match safe_get_feature(key, example)? {
        Feature::Bool(value) => Some(value as i32 as f32),
        Feature::Int32(value) => Some(value as f32),
        Feature::Float(value) => Some(value),
        _ => None,
    }
}

/// Preprocesses the examples with a configuration.
pub struct ExamplePreprocessor;

impl ExamplePreprocessor {
    /// `Process`. Returns the combined error codes. Clears all features except
    /// the vectorized one if `clear_other_features` is set.
    pub fn process(
        config: &ExamplePreprocessorConfig,
        example: &mut RankerExample,
        clear_other_features: bool,
    ) -> u32 {
        // The C++ operands of `|` are not sequenced. They run in this order here.
        let mut error_code = Self::add_missing_features(config, example);
        error_code |= Self::normalize_features(config, example);
        error_code |= Self::add_bucketized_features(config, example);
        error_code |= Self::convert_to_string_features(config, example);
        error_code |= Self::vectorization(config, example, clear_other_features);
        error_code
    }

    /// `FeatureFullname`: the name, and the value after an underscore if the
    /// value is not empty.
    pub fn feature_fullname(feature_name: &[u8], feature_value: &[u8]) -> Vec<u8> {
        if feature_value.is_empty() {
            return feature_name.to_vec();
        }
        let mut fullname = Vec::with_capacity(feature_name.len() + 1 + feature_value.len());
        fullname.extend_from_slice(feature_name);
        fullname.push(b'_');
        fullname.extend_from_slice(feature_value);
        fullname
    }

    /// `AddMissingFeatures`. Always returns `Success`.
    fn add_missing_features(
        config: &ExamplePreprocessorConfig,
        example: &mut RankerExample,
    ) -> u32 {
        for feature_name in &config.missing_features {
            // If a feature is missing in the example, note its name as a value of
            // the special feature. Setting a string list clears the feature if it
            // holds another type, as the protobuf oneof does.
            if !example.features.contains_key(feature_name) {
                let entry = example
                    .features
                    .entry(MISSING_FEATURE_DEFAULT_NAME.to_vec())
                    .or_default();
                if !matches!(entry, Feature::StringList(_)) {
                    *entry = Feature::StringList(Vec::new());
                }
                if let Feature::StringList(values) = entry {
                    values.push(feature_name.clone());
                }
            }
        }
        PreprocessErrorCode::Success as u32
    }

    /// `AddBucketizedFeatures`. A numeric feature becomes the index of its
    /// bucket as a string.
    fn add_bucketized_features(
        config: &ExamplePreprocessorConfig,
        example: &mut RankerExample,
    ) -> u32 {
        let mut error_code = PreprocessErrorCode::Success as u32;
        for (feature_name, bucketizer) in &config.bucketizers {
            // A missing feature is skipped. It is handled later as a missing
            // one-hot feature.
            let Some(feature) = safe_get_feature(feature_name, example) else {
                continue;
            };
            // Only int32 and float values can be bucketized.
            let value = match feature {
                Feature::Int32(value) => value as f32,
                Feature::Float(value) => value,
                _ => {
                    error_code |= PreprocessErrorCode::NonbucketizableFeatureType as u32;
                    continue;
                }
            };
            // The bucket is the index of the first boundary that is above the value.
            let boundaries = &bucketizer.boundaries;
            let index = boundaries
                .iter()
                .position(|&boundary| value < boundary)
                .unwrap_or(boundaries.len());
            example.features.insert(
                feature_name.clone(),
                Feature::String(index.to_string().into_bytes()),
            );
        }
        error_code
    }

    /// `NormalizeFeatures`. Divides the numeric features and clamps them to
    /// [-1.0, 1.0] as float features.
    fn normalize_features(config: &ExamplePreprocessorConfig, example: &mut RankerExample) -> u32 {
        let mut error_code = PreprocessErrorCode::Success as u32;
        for (feature_name, &normalizer) in &config.normalizers {
            let Some(mut feature_value) = get_feature_value_as_float(feature_name, example) else {
                error_code |= PreprocessErrorCode::NonNormalizableFeatureType as u32;
                continue;
            };
            if normalizer == 0.0 {
                error_code |= PreprocessErrorCode::NormalizerIsZero as u32;
            } else {
                feature_value /= normalizer;
            }
            // Truncate to be within [-1.0, 1.0]. NaN stays NaN, as in std::clamp.
            let clamped = feature_value.clamp(-1.0, 1.0);
            example
                .features
                .insert(feature_name.clone(), Feature::Float(clamped));
        }
        error_code
    }

    /// `ConvertToStringFeatures`. Bools and int32 values become strings. Other
    /// types are reported and left as they are.
    fn convert_to_string_features(
        config: &ExamplePreprocessorConfig,
        example: &mut RankerExample,
    ) -> u32 {
        let mut error_code = PreprocessErrorCode::Success as u32;
        for feature_name in &config.convert_to_string_features {
            let Some(feature) = example.features.get_mut(feature_name) else {
                continue;
            };
            match feature {
                Feature::Bool(value) => {
                    *feature = Feature::String(i32::from(*value).to_string().into_bytes());
                }
                Feature::Int32(value) => {
                    *feature = Feature::String(value.to_string().into_bytes());
                }
                Feature::String(_) => {}
                _ => {
                    error_code |= PreprocessErrorCode::NonConvertibleToStringFeatureType as u32;
                }
            }
        }
        error_code
    }

    /// `Vectorization`. Adds the vectorized feature with one float for each
    /// index of the configuration.
    fn vectorization(
        config: &ExamplePreprocessorConfig,
        example: &mut RankerExample,
        clear_other_features: bool,
    ) -> u32 {
        if config.feature_indices.is_empty() {
            // Nothing is vectorized, and the features are kept as they are.
            return PreprocessErrorCode::Success as u32;
        }
        let mut vectorized_features = vec![0.0_f32; config.feature_indices.len()];
        let mut error_code = PreprocessErrorCode::Success as u32;
        for field in ExampleFloatIterator::new(example) {
            error_code |= field.error;
            if field.error != PreprocessErrorCode::Success as u32 {
                continue;
            }
            match config.feature_indices.get(&field.fullname) {
                // An index outside the vector is ignored.
                Some(&index) => {
                    if let Some(slot) = usize::try_from(index)
                        .ok()
                        .and_then(|index| vectorized_features.get_mut(index))
                    {
                        *slot = field.value;
                    }
                }
                None => error_code |= PreprocessErrorCode::NoFeatureIndexFound as u32,
            }
        }
        if clear_other_features {
            example.clear_features();
        }
        example.features.insert(
            VECTORIZED_FEATURE_DEFAULT_NAME.to_vec(),
            Feature::FloatList(vectorized_features),
        );
        error_code
    }
}

/// One value of a feature, as [`ExampleFloatIterator`] yields it.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// The full name of the value.
    pub fullname: Vec<u8>,
    pub value: f32,
    /// An error code of [`PreprocessErrorCode`], or `Success`.
    pub error: u32,
}

/// Walks the values of the features of an example. A string list gives one
/// field for each of its strings.
pub struct ExampleFloatIterator<'a> {
    features: Vec<(&'a [u8], &'a Feature)>,
    feature_index: usize,
    string_list_index: usize,
}

impl<'a> ExampleFloatIterator<'a> {
    pub fn new(example: &'a RankerExample) -> Self {
        Self {
            features: example
                .features
                .iter()
                .map(|(name, feature)| (name.as_slice(), feature))
                .collect(),
            feature_index: 0,
            string_list_index: 0,
        }
    }

    /// `operator*`: the field at the current position.
    fn current(&self) -> Field {
        let Some(&(feature_name, feature)) = self.features.get(self.feature_index) else {
            // Only reached past the end, where the C++ dereference is undefined.
            return Field {
                fullname: Vec::new(),
                value: 1.0,
                error: PreprocessErrorCode::InvalidFeatureType as u32,
            };
        };
        let mut field = Field {
            fullname: feature_name.to_vec(),
            value: 1.0,
            error: PreprocessErrorCode::Success as u32,
        };
        match feature {
            Feature::Bool(value) => field.value = i32::from(*value) as f32,
            Feature::Int32(value) => field.value = *value as f32,
            Feature::Float(value) => field.value = *value,
            Feature::String(value) => {
                field.fullname = ExamplePreprocessor::feature_fullname(feature_name, value);
            }
            Feature::StringList(values) => match values.get(self.string_list_index) {
                Some(value) => {
                    field.fullname = ExamplePreprocessor::feature_fullname(feature_name, value);
                }
                None => {
                    // This happens when a string list has no value.
                    field.error = PreprocessErrorCode::InvalidFeatureListIndex as u32;
                }
            },
            Feature::NotSet | Feature::FloatList(_) => {
                field.error = PreprocessErrorCode::InvalidFeatureType as u32;
            }
        }
        field
    }

    /// `operator++`.
    fn advance(&mut self) {
        let Some(&(_, feature)) = self.features.get(self.feature_index) else {
            return;
        };
        match feature {
            Feature::StringList(values) => {
                if self.string_list_index + 1 < values.len() {
                    // Not at the last element: move to the next string.
                    self.string_list_index += 1;
                } else {
                    // At the last element: move to the next feature.
                    self.string_list_index = 0;
                    self.feature_index += 1;
                }
            }
            _ => self.feature_index += 1,
        }
    }
}

impl Iterator for ExampleFloatIterator<'_> {
    type Item = Field;

    fn next(&mut self) -> Option<Field> {
        if self.feature_index >= self.features.len() {
            return None;
        }
        let field = self.current();
        self.advance();
        Some(field)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> Vec<u8> {
        text.as_bytes().to_vec()
    }

    #[test]
    fn fullname_joins_with_underscore() {
        assert_eq!(
            b"a".to_vec(),
            ExamplePreprocessor::feature_fullname(b"a", b"")
        );
        assert_eq!(
            b"a_b".to_vec(),
            ExamplePreprocessor::feature_fullname(b"a", b"b")
        );
    }

    #[test]
    fn missing_features_are_listed() {
        let config = ExamplePreprocessorConfig {
            missing_features: vec![name("x"), name("y")],
            ..Default::default()
        };
        let mut example = RankerExample::default();
        example.features.insert(name("y"), Feature::Float(1.0));
        let error = ExamplePreprocessor::process(&config, &mut example, false);
        assert_eq!(0, error);
        assert_eq!(
            Some(&Feature::StringList(vec![name("x")])),
            example.features.get(MISSING_FEATURE_DEFAULT_NAME)
        );
    }

    #[test]
    fn bucketizer_gives_bucket_index() {
        let mut config = ExamplePreprocessorConfig::default();
        config.bucketizers.insert(
            name("age"),
            Boundaries {
                boundaries: vec![10.0, 20.0],
            },
        );
        let mut example = RankerExample::default();
        example.features.insert(name("age"), Feature::Int32(15));
        ExamplePreprocessor::process(&config, &mut example, false);
        assert_eq!(
            Some(&Feature::String(name("1"))),
            example.features.get(&name("age"))
        );
    }

    #[test]
    fn bucketizer_rejects_other_types() {
        let mut config = ExamplePreprocessorConfig::default();
        config
            .bucketizers
            .insert(name("flag"), Boundaries::default());
        let mut example = RankerExample::default();
        example.features.insert(name("flag"), Feature::Bool(true));
        let error = ExamplePreprocessor::process(&config, &mut example, false);
        assert_eq!(
            PreprocessErrorCode::NonbucketizableFeatureType as u32,
            error & 2
        );
        assert_eq!(
            Some(&Feature::Bool(true)),
            example.features.get(&name("flag"))
        );
    }

    #[test]
    fn normalizer_divides_and_clamps() {
        let mut config = ExamplePreprocessorConfig::default();
        config.normalizers.insert(name("a"), 10.0);
        config.normalizers.insert(name("b"), 0.0);
        config.normalizers.insert(name("c"), 1.0);
        let mut example = RankerExample::default();
        example.features.insert(name("a"), Feature::Int32(5));
        example.features.insert(name("b"), Feature::Float(3.0));
        example.features.insert(name("c"), Feature::Bool(true));
        let error = ExamplePreprocessor::process(&config, &mut example, false);
        assert_eq!(PreprocessErrorCode::NormalizerIsZero as u32, error & 64);
        assert_eq!(Some(&Feature::Float(0.5)), example.features.get(&name("a")));
        assert_eq!(Some(&Feature::Float(1.0)), example.features.get(&name("b")));
        assert_eq!(Some(&Feature::Float(1.0)), example.features.get(&name("c")));
    }

    #[test]
    fn normalizer_reports_missing_and_string_features() {
        let mut config = ExamplePreprocessorConfig::default();
        config.normalizers.insert(name("s"), 1.0);
        config.normalizers.insert(name("missing"), 1.0);
        let mut example = RankerExample::default();
        example
            .features
            .insert(name("s"), Feature::String(name("x")));
        let error = ExamplePreprocessor::process(&config, &mut example, false);
        assert_eq!(
            PreprocessErrorCode::NonNormalizableFeatureType as u32,
            error & 16
        );
    }

    #[test]
    fn convert_to_string() {
        let config = ExamplePreprocessorConfig {
            convert_to_string_features: vec![name("b"), name("i"), name("s"), name("f")],
            ..Default::default()
        };
        let mut example = RankerExample::default();
        example.features.insert(name("b"), Feature::Bool(true));
        example.features.insert(name("i"), Feature::Int32(-7));
        example
            .features
            .insert(name("s"), Feature::String(name("keep")));
        example.features.insert(name("f"), Feature::Float(1.5));
        let error = ExamplePreprocessor::process(&config, &mut example, false);
        assert_eq!(
            PreprocessErrorCode::NonConvertibleToStringFeatureType as u32,
            error & 32
        );
        assert_eq!(
            Some(&Feature::String(name("1"))),
            example.features.get(&name("b"))
        );
        assert_eq!(
            Some(&Feature::String(name("-7"))),
            example.features.get(&name("i"))
        );
        assert_eq!(
            Some(&Feature::String(name("keep"))),
            example.features.get(&name("s"))
        );
        assert_eq!(Some(&Feature::Float(1.5)), example.features.get(&name("f")));
    }

    #[test]
    fn vectorization_sets_indices() {
        let mut config = ExamplePreprocessorConfig::default();
        config.feature_indices.insert(name("a"), 0);
        config.feature_indices.insert(name("s_x"), 2);
        config.feature_indices.insert(name("z"), 1);
        let mut example = RankerExample::default();
        example.features.insert(name("a"), Feature::Float(0.25));
        example
            .features
            .insert(name("s"), Feature::StringList(vec![name("x"), name("y")]));
        let error = ExamplePreprocessor::process(&config, &mut example, false);
        assert_eq!(PreprocessErrorCode::NoFeatureIndexFound as u32, error & 1);
        assert_eq!(
            Some(&Feature::FloatList(vec![0.25, 0.0, 1.0])),
            example.features.get(VECTORIZED_FEATURE_DEFAULT_NAME)
        );
    }

    #[test]
    fn empty_string_list_is_an_error() {
        let mut example = RankerExample::default();
        example
            .features
            .insert(name("s"), Feature::StringList(Vec::new()));
        let fields: Vec<Field> = ExampleFloatIterator::new(&example).collect();
        assert_eq!(1, fields.len());
        assert_eq!(
            PreprocessErrorCode::InvalidFeatureListIndex as u32,
            fields[0].error
        );
    }

    #[test]
    fn invalid_type_is_an_error_and_float_list_is_skipped() {
        let mut example = RankerExample::default();
        example.features.insert(name("n"), Feature::NotSet);
        example
            .features
            .insert(name("l"), Feature::FloatList(vec![1.0]));
        let fields: Vec<Field> = ExampleFloatIterator::new(&example).collect();
        assert_eq!(2, fields.len());
        assert_eq!(name("l"), fields[0].fullname);
        assert_eq!(
            PreprocessErrorCode::InvalidFeatureType as u32,
            fields[0].error
        );
        assert_eq!(
            PreprocessErrorCode::InvalidFeatureType as u32,
            fields[1].error
        );
    }

    #[test]
    fn iterator_visits_each_string_of_a_list() {
        let mut example = RankerExample::default();
        example
            .features
            .insert(name("s"), Feature::StringList(vec![name("p"), name("q")]));
        example.features.insert(name("b"), Feature::Bool(false));
        let fields: Vec<Field> = ExampleFloatIterator::new(&example).collect();
        let names: Vec<Vec<u8>> = fields.iter().map(|f| f.fullname.clone()).collect();
        assert_eq!(vec![name("b"), name("s_p"), name("s_q")], names);
        assert_eq!(0.0, fields[0].value);
    }

    #[test]
    fn clear_other_features_keeps_vector() {
        let mut config = ExamplePreprocessorConfig::default();
        config.feature_indices.insert(name("a"), 0);
        let mut example = RankerExample::default();
        example.features.insert(name("a"), Feature::Int32(4));
        example.features.insert(name("other"), Feature::Int32(5));
        let error = ExamplePreprocessor::process(&config, &mut example, true);
        // The feature "other" has no index.
        assert_eq!(PreprocessErrorCode::NoFeatureIndexFound as u32, error);
        assert_eq!(1, example.features.len());
        assert_eq!(
            Some(&Feature::FloatList(vec![4.0])),
            example.features.get(VECTORIZED_FEATURE_DEFAULT_NAME)
        );
    }

    #[test]
    fn empty_indices_change_nothing() {
        let config = ExamplePreprocessorConfig::default();
        let mut example = RankerExample::default();
        example.features.insert(name("a"), Feature::Int32(4));
        let before = example.clone();
        assert_eq!(0, ExamplePreprocessor::process(&config, &mut example, true));
        assert_eq!(before, example);
    }
}
