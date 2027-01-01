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
            // Only reached past the end, where no field is left.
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
    use std::collections::BTreeMap;

    const BOOL_NAME: &[u8] = b"bool_feature";
    const BOOL_VALUE: bool = true;
    const INT32_NAME: &[u8] = b"int32_feature";
    const INT32_VALUE: i32 = 2;
    const FLOAT_NAME: &[u8] = b"float_feature";
    const FLOAT_VALUE: f32 = 3.0;
    const ONE_HOT_NAME: &[u8] = b"one_hot_feature";
    const ELEM1: &[u8] = b"elem1";
    const ELEM2: &[u8] = b"elem2";
    const ONE_HOT_VALUE: &[u8] = ELEM1;
    const SPARSE_NAME: &[u8] = b"sparse_feature";

    const SUCCESS: u32 = PreprocessErrorCode::Success as u32;
    const NO_FEATURE_INDEX_FOUND: u32 = PreprocessErrorCode::NoFeatureIndexFound as u32;
    const NONBUCKETIZABLE_FEATURE_TYPE: u32 =
        PreprocessErrorCode::NonbucketizableFeatureType as u32;
    const INVALID_FEATURE_TYPE: u32 = PreprocessErrorCode::InvalidFeatureType as u32;
    const INVALID_FEATURE_LIST_INDEX: u32 = PreprocessErrorCode::InvalidFeatureListIndex as u32;
    const NON_NORMALIZABLE_FEATURE_TYPE: u32 =
        PreprocessErrorCode::NonNormalizableFeatureType as u32;
    const NORMALIZER_IS_ZERO: u32 = PreprocessErrorCode::NormalizerIsZero as u32;
    const NON_CONVERTIBLE_TO_STRING_FEATURE_TYPE: u32 =
        PreprocessErrorCode::NonConvertibleToStringFeatureType as u32;

    /// `ExamplePreprocessorTest::SetUp`: the example of the tests.
    fn fixture() -> RankerExample {
        let mut example = RankerExample::default();
        let features = &mut example.features;
        features.insert(BOOL_NAME.to_vec(), Feature::Bool(BOOL_VALUE));
        features.insert(INT32_NAME.to_vec(), Feature::Int32(INT32_VALUE));
        features.insert(FLOAT_NAME.to_vec(), Feature::Float(FLOAT_VALUE));
        features.insert(
            ONE_HOT_NAME.to_vec(),
            Feature::String(ONE_HOT_VALUE.to_vec()),
        );
        features.insert(
            SPARSE_NAME.to_vec(),
            Feature::StringList(vec![ELEM1.to_vec(), ELEM2.to_vec()]),
        );
        example
    }

    /// `ExamplePreprocessor::Process` with the default `clear_other_features`.
    fn process(config: &ExamplePreprocessorConfig, example: &mut RankerExample) -> u32 {
        ExamplePreprocessor::process(config, example, false)
    }

    /// `ExamplePreprocessor::FeatureFullname`.
    fn fullname(name: &[u8], value: &[u8]) -> Vec<u8> {
        ExamplePreprocessor::feature_fullname(name, value)
    }

    /// `AddMissingFeatures`.
    #[test]
    fn add_missing_features() {
        let mut example = fixture();
        let mut expected = example.clone();
        let mut config = ExamplePreprocessorConfig::default();
        // Adding a missing feature label to an existing feature has no effect.
        config.missing_features.push(BOOL_NAME.to_vec());
        assert_eq!(SUCCESS, process(&config, &mut example));
        assert_eq!(expected, example);

        config = ExamplePreprocessorConfig::default();
        // Adding a missing feature label to a non-existing feature returns a
        // "_MissingFeature" feature with a list of feature names.
        let foo = b"foo".to_vec();
        config.missing_features.push(foo.clone());
        assert_eq!(SUCCESS, process(&config, &mut example));
        expected.features.insert(
            MISSING_FEATURE_DEFAULT_NAME.to_vec(),
            Feature::StringList(vec![foo]),
        );
        assert_eq!(expected, example);
    }

    /// `AddBucketizeFeatures`.
    #[test]
    fn add_bucketize_features() {
        let mut example = fixture();
        let mut expected = example.clone();
        {
            // Adding a bucketized feature to a non-existing feature returns the
            // same example.
            let mut config = ExamplePreprocessorConfig::default();
            config.bucketizers.insert(
                b"foo".to_vec(),
                Boundaries {
                    boundaries: vec![0.5],
                },
            );
            assert_eq!(SUCCESS, process(&config, &mut example));
            assert_eq!(expected, example);
        }
        {
            // Bucketizing a bool feature returns the same example.
            let mut config = ExamplePreprocessorConfig::default();
            config.bucketizers.insert(
                BOOL_NAME.to_vec(),
                Boundaries {
                    boundaries: vec![0.5],
                },
            );
            assert_eq!(NONBUCKETIZABLE_FEATURE_TYPE, process(&config, &mut example));
            assert_eq!(expected, example);
        }
        {
            // Bucketizing a string feature returns the same example.
            let mut config = ExamplePreprocessorConfig::default();
            config.bucketizers.insert(
                ONE_HOT_NAME.to_vec(),
                Boundaries {
                    boundaries: vec![0.5],
                },
            );
            assert_eq!(NONBUCKETIZABLE_FEATURE_TYPE, process(&config, &mut example));
            assert_eq!(expected, example);
        }
        {
            // Bucketizing an int32 feature with 3 boundaries.
            let mut config = ExamplePreprocessorConfig::default();
            config.bucketizers.insert(
                INT32_NAME.to_vec(),
                Boundaries {
                    boundaries: vec![
                        (INT32_VALUE - 2) as f32,
                        (INT32_VALUE - 1) as f32,
                        (INT32_VALUE + 1) as f32,
                    ],
                },
            );
            assert_eq!(SUCCESS, process(&config, &mut example));
            expected
                .features
                .insert(INT32_NAME.to_vec(), Feature::String(b"2".to_vec()));
            assert_eq!(expected, example);
        }
        {
            // Bucketizing a float feature with 3 boundaries.
            let mut config = ExamplePreprocessorConfig::default();
            config.bucketizers.insert(
                FLOAT_NAME.to_vec(),
                Boundaries {
                    boundaries: vec![
                        (f64::from(FLOAT_VALUE) - 0.2) as f32,
                        (f64::from(FLOAT_VALUE) - 0.1) as f32,
                        (f64::from(FLOAT_VALUE) + 0.1) as f32,
                    ],
                },
            );
            assert_eq!(SUCCESS, process(&config, &mut example));
            expected
                .features
                .insert(FLOAT_NAME.to_vec(), Feature::String(b"2".to_vec()));
            assert_eq!(expected, example);
        }
        {
            // Bucketizing a float feature with a value equal to a boundary.
            let mut config = ExamplePreprocessorConfig::default();
            example
                .features
                .insert(FLOAT_NAME.to_vec(), Feature::Float(FLOAT_VALUE));
            config.bucketizers.insert(
                FLOAT_NAME.to_vec(),
                Boundaries {
                    boundaries: vec![
                        (f64::from(FLOAT_VALUE) - 0.2) as f32,
                        (f64::from(FLOAT_VALUE) - 0.1) as f32,
                        FLOAT_VALUE,
                        (f64::from(FLOAT_VALUE) + 0.1) as f32,
                    ],
                },
            );
            assert_eq!(SUCCESS, process(&config, &mut example));
            expected
                .features
                .insert(FLOAT_NAME.to_vec(), Feature::String(b"3".to_vec()));
            assert_eq!(expected, example);
        }
    }

    /// `NormalizeFeatures`.
    #[test]
    fn normalize_features() {
        let mut example = fixture();
        let mut expected = example.clone();
        let mut config = ExamplePreprocessorConfig::default();
        config
            .normalizers
            .insert(INT32_NAME.to_vec(), (INT32_VALUE - 1) as f32);
        config
            .normalizers
            .insert(FLOAT_NAME.to_vec(), FLOAT_VALUE + 1.0);
        expected
            .features
            .insert(INT32_NAME.to_vec(), Feature::Float(1.0));
        expected.features.insert(
            FLOAT_NAME.to_vec(),
            Feature::Float(FLOAT_VALUE / (FLOAT_VALUE + 1.0)),
        );
        assert_eq!(SUCCESS, process(&config, &mut example));
        assert_eq!(expected, example);

        // A zero normalizer returns an error.
        config.normalizers.insert(FLOAT_NAME.to_vec(), 0.0);
        assert_eq!(NORMALIZER_IS_ZERO, process(&config, &mut example));
    }

    /// `ZeroNormalizerReturnsError`.
    #[test]
    fn zero_normalizer_returns_error() {
        let mut example = fixture();
        let mut config = ExamplePreprocessorConfig::default();
        config.normalizers.insert(FLOAT_NAME.to_vec(), 0.0);
        assert_eq!(NORMALIZER_IS_ZERO, process(&config, &mut example));
    }

    /// `ConvertToStringFeatures`.
    #[test]
    fn convert_to_string_features() {
        let mut example = fixture();
        let mut expected = example.clone();
        let config = ExamplePreprocessorConfig {
            convert_to_string_features: vec![
                BOOL_NAME.to_vec(),
                INT32_NAME.to_vec(),
                ONE_HOT_NAME.to_vec(),
            ],
            ..Default::default()
        };
        assert_eq!(SUCCESS, process(&config, &mut example));
        expected
            .features
            .insert(BOOL_NAME.to_vec(), Feature::String(b"1".to_vec()));
        expected
            .features
            .insert(INT32_NAME.to_vec(), Feature::String(b"2".to_vec()));
        assert_eq!(expected, example);
    }

    /// `ConvertFloatFeatureToStringFeatureReturnsError`.
    #[test]
    fn convert_float_feature_to_string_feature_returns_error() {
        let mut example = fixture();
        let mut config = ExamplePreprocessorConfig::default();
        config.convert_to_string_features.push(FLOAT_NAME.to_vec());
        assert_eq!(
            NON_CONVERTIBLE_TO_STRING_FEATURE_TYPE,
            process(&config, &mut example)
        );
    }

    /// `Vectorization`.
    #[test]
    fn vectorization() {
        let mut config = ExamplePreprocessorConfig::default();
        // A bool feature puts its value in its place.
        config.feature_indices.insert(BOOL_NAME.to_vec(), 0);
        // An int32 feature puts its value in its place.
        config.feature_indices.insert(INT32_NAME.to_vec(), 1);
        // A float feature puts its value in its place.
        config.feature_indices.insert(FLOAT_NAME.to_vec(), 2);
        // A string value is vectorized as 1.0.
        config
            .feature_indices
            .insert(fullname(ONE_HOT_NAME, ONE_HOT_VALUE), 3);
        // A string list value is vectorized as 1.0.
        config
            .feature_indices
            .insert(fullname(SPARSE_NAME, ELEM1), 4);
        config
            .feature_indices
            .insert(fullname(SPARSE_NAME, ELEM2), 5);
        // A string list value with an element that is not in the example sets
        // its place to 0.0.
        config
            .feature_indices
            .insert(fullname(SPARSE_NAME, b"foo"), 5);
        // A non-existing feature puts 0 in its place.
        config.feature_indices.insert(b"bar".to_vec(), 6);

        let mut example = fixture();
        let mut example_vec_expected = fixture();
        example_vec_expected.features.insert(
            VECTORIZED_FEATURE_DEFAULT_NAME.to_vec(),
            Feature::FloatList(vec![
                1.0,
                INT32_VALUE as f32,
                FLOAT_VALUE,
                1.0,
                1.0,
                1.0,
                0.0,
                0.0,
            ]),
        );
        assert_eq!(SUCCESS, process(&config, &mut example));
        assert_eq!(example_vec_expected, example);

        // An example with an extra numeric feature gets kNoFeatureIndexFound.
        let mut example_with_extra_numeric = fixture();
        example_with_extra_numeric
            .features
            .insert(b"foo".to_vec(), Feature::Float(1.0));
        assert_eq!(
            NO_FEATURE_INDEX_FOUND,
            process(&config, &mut example_with_extra_numeric)
        );

        // An example with an extra one-hot feature gets kNoFeatureIndexFound.
        let mut example_with_extra_one_hot = fixture();
        example_with_extra_one_hot
            .features
            .insert(b"foo".to_vec(), Feature::String(b"bar".to_vec()));
        assert_eq!(
            NO_FEATURE_INDEX_FOUND,
            process(&config, &mut example_with_extra_one_hot)
        );

        // An example with an extra sparse feature value gets kNoFeatureIndexFound.
        let mut example_with_extra_sparse = fixture();
        if let Some(Feature::StringList(values)) =
            example_with_extra_sparse.features.get_mut(SPARSE_NAME)
        {
            values.push(b"bar".to_vec());
        }
        assert_eq!(
            NO_FEATURE_INDEX_FOUND,
            process(&config, &mut example_with_extra_sparse)
        );
    }

    /// `MultipleErrorCode`.
    #[test]
    fn multiple_error_code() {
        let mut config = ExamplePreprocessorConfig::default();
        config.feature_indices.insert(INT32_NAME.to_vec(), 0);
        config.feature_indices.insert(FLOAT_NAME.to_vec(), 1);
        config.bucketizers.insert(
            ONE_HOT_NAME.to_vec(),
            Boundaries {
                boundaries: vec![0.5],
            },
        );
        let mut example = fixture();
        let mut example_vec_expected = fixture();
        example_vec_expected.features.insert(
            VECTORIZED_FEATURE_DEFAULT_NAME.to_vec(),
            Feature::FloatList(vec![INT32_VALUE as f32, FLOAT_VALUE]),
        );
        let error_code = process(&config, &mut example);
        // The error code contains the features of the example that have no index.
        assert_ne!(0, error_code & NO_FEATURE_INDEX_FOUND);
        // The error code contains the features that are not bucketizable.
        assert_ne!(0, error_code & NONBUCKETIZABLE_FEATURE_TYPE);
        // There is no kInvalidFeatureType error.
        assert_eq!(0, error_code & INVALID_FEATURE_TYPE);
        // Only two elements are vectorized correctly.
        assert_eq!(example_vec_expected, example);
    }

    /// `ExampleFloatIterator`.
    #[test]
    fn example_float_iterator() {
        let example = fixture();
        let mut float_example: BTreeMap<Vec<u8>, f32> = BTreeMap::new();
        for field in ExampleFloatIterator::new(&example) {
            assert_eq!(SUCCESS, field.error);
            float_example.insert(field.fullname, field.value);
        }
        let mut float_example_expected: BTreeMap<Vec<u8>, f32> = BTreeMap::new();
        float_example_expected.insert(BOOL_NAME.to_vec(), 1.0);
        float_example_expected.insert(INT32_NAME.to_vec(), INT32_VALUE as f32);
        float_example_expected.insert(FLOAT_NAME.to_vec(), FLOAT_VALUE);
        float_example_expected.insert(fullname(ONE_HOT_NAME, ONE_HOT_VALUE), 1.0);
        float_example_expected.insert(fullname(SPARSE_NAME, ELEM1), 1.0);
        float_example_expected.insert(fullname(SPARSE_NAME, ELEM2), 1.0);
        assert_eq!(float_example_expected, float_example);
    }

    /// `ExampleFloatIteratorError`.
    #[test]
    fn example_float_iterator_error() {
        let mut example = RankerExample::default();
        example.features.insert(b"foo".to_vec(), Feature::NotSet);
        example
            .features
            .insert(b"bar".to_vec(), Feature::StringList(Vec::new()));
        let fields: Vec<Field> = ExampleFloatIterator::new(&example).collect();
        for field in &fields {
            if field.fullname == b"foo" {
                assert_eq!(INVALID_FEATURE_TYPE, field.error);
            }
            if field.fullname == b"bar" {
                assert_eq!(INVALID_FEATURE_LIST_INDEX, field.error);
            }
        }
        // The iterator found the two fields.
        assert_eq!(2, fields.len());
    }

    #[test]
    fn non_normalizable_feature_reports_error() {
        let mut example = fixture();
        let mut config = ExamplePreprocessorConfig::default();
        config.normalizers.insert(ONE_HOT_NAME.to_vec(), 1.0);
        assert_eq!(
            NON_NORMALIZABLE_FEATURE_TYPE,
            process(&config, &mut example)
        );
    }
}
