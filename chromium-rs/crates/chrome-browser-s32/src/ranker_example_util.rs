// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/power/ml/smart_dim/ranker_example_util.h` and
//! `.cc`.
//!
//! No crate has `ranker_example.pb.h`. The C++ reads the `features` map of the
//! `RankerExample` message and the oneof of its `Feature` message. Those are
//! the two types below, with the fields that these functions use. The oneof
//! has no value set in the `Default` of `Feature`, as in the protocol buffer.

use std::collections::BTreeMap;

/// `assist_ranker::Feature`: one value of the oneof `feature_type`.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Feature {
    /// `kFeatureTypeNotSet`: no value is set.
    #[default]
    NotSet,
    /// `bool_value`.
    BoolValue(bool),
    /// `int32_value`.
    Int32Value(i32),
    /// `float_value`.
    FloatValue(f32),
    /// `string_value`.
    StringValue(String),
}

/// `assist_ranker::RankerExample`: the features of one example, by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RankerExample {
    /// `features`: a map from the feature name to its value.
    pub features: BTreeMap<String, Feature>,
}

/// `SafeGetFeature`: returns true if `example` has a feature named `key`, and
/// copies it to `feature` if `feature` is given.
pub fn safe_get_feature(key: &str, example: &RankerExample, feature: Option<&mut Feature>) -> bool {
    match example.features.get(key) {
        Some(found) => {
            if let Some(feature) = feature {
                *feature = found.clone();
            }
            true
        }
        None => false,
    }
}

/// `GetFeatureValueAsFloat`: returns true and writes the value of a bool, int32
/// or float feature to `value`. For any other feature, `value` is not written.
pub fn get_feature_value_as_float(key: &str, example: &RankerExample, value: &mut f32) -> bool {
    let mut feature = Feature::default();
    if !safe_get_feature(key, example, Some(&mut feature)) {
        return false;
    }
    match feature {
        Feature::BoolValue(bool_value) => {
            *value = if bool_value { 1.0 } else { 0.0 };
        }
        Feature::Int32Value(int32_value) => {
            *value = int32_value as f32;
        }
        Feature::FloatValue(float_value) => {
            *value = float_value;
        }
        Feature::NotSet | Feature::StringValue(_) => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPSILON: f32 = 0.00000001;

    struct RankerExampleUtilTest {
        example: RankerExample,
        bool_name: &'static str,
        bool_value: bool,
        int32_name: &'static str,
        int32_value: i32,
        float_name: &'static str,
        float_value: f32,
        one_hot_name: &'static str,
        one_hot_value: &'static str,
    }

    /// `RankerExampleUtilTest::SetUp`.
    fn setup() -> RankerExampleUtilTest {
        let bool_name = "bool_feature";
        let bool_value = true;
        let int32_name = "int32_feature";
        let int32_value = 2;
        let float_name = "float_feature";
        let float_value = 3.0f32;
        let one_hot_name = "one_hot_feature";
        let one_hot_value = "elem1";
        let mut example = RankerExample::default();
        example
            .features
            .insert(bool_name.to_string(), Feature::BoolValue(bool_value));
        example
            .features
            .insert(int32_name.to_string(), Feature::Int32Value(int32_value));
        example
            .features
            .insert(float_name.to_string(), Feature::FloatValue(float_value));
        example.features.insert(
            one_hot_name.to_string(),
            Feature::StringValue(one_hot_value.to_string()),
        );
        RankerExampleUtilTest {
            example,
            bool_name,
            bool_value,
            int32_name,
            int32_value,
            float_name,
            float_value,
            one_hot_name,
            one_hot_value,
        }
    }

    #[test]
    fn check_feature() {
        let t = setup();
        assert!(safe_get_feature(t.bool_name, &t.example, None));
        assert!(safe_get_feature(t.int32_name, &t.example, None));
        assert!(safe_get_feature(t.float_name, &t.example, None));
        assert!(safe_get_feature(t.one_hot_name, &t.example, None));
        assert!(!safe_get_feature("", &t.example, None));
        assert!(!safe_get_feature("foo", &t.example, None));
    }

    #[test]
    fn safe_get_feature_copies_the_feature() {
        let t = setup();
        let mut feature = Feature::default();
        assert!(safe_get_feature(
            t.bool_name,
            &t.example,
            Some(&mut feature)
        ));
        assert_eq!(feature, Feature::BoolValue(t.bool_value));

        feature = Feature::default();
        assert!(safe_get_feature(
            t.int32_name,
            &t.example,
            Some(&mut feature)
        ));
        assert_eq!(feature, Feature::Int32Value(t.int32_value));

        feature = Feature::default();
        assert!(safe_get_feature(
            t.float_name,
            &t.example,
            Some(&mut feature)
        ));
        match feature {
            Feature::FloatValue(value) => assert!((t.float_value - value).abs() < EPSILON),
            other => panic!("unexpected feature {other:?}"),
        }

        feature = Feature::default();
        assert!(safe_get_feature(
            t.one_hot_name,
            &t.example,
            Some(&mut feature)
        ));
        assert_eq!(feature, Feature::StringValue(t.one_hot_value.to_string()));

        feature = Feature::default();
        assert!(!safe_get_feature("", &t.example, Some(&mut feature)));
        assert!(!safe_get_feature("foo", &t.example, Some(&mut feature)));
    }

    #[test]
    fn get_feature_value_as_float_converts_values() {
        let t = setup();
        let mut value = 0.0f32;
        assert!(get_feature_value_as_float(
            t.bool_name,
            &t.example,
            &mut value
        ));
        assert!((1.0 - value).abs() < EPSILON);

        assert!(get_feature_value_as_float(
            t.int32_name,
            &t.example,
            &mut value
        ));
        assert!((2.0 - value).abs() < EPSILON);

        assert!(get_feature_value_as_float(
            t.float_name,
            &t.example,
            &mut value
        ));
        assert!((3.0 - value).abs() < EPSILON);

        assert!(!get_feature_value_as_float(
            t.one_hot_name,
            &t.example,
            &mut value
        ));
        // The value remains unchanged if the function returns false.
        assert!((3.0 - value).abs() < EPSILON);

        assert!(!get_feature_value_as_float("", &t.example, &mut value));
        assert!(!get_feature_value_as_float("foo", &t.example, &mut value));
    }

    #[test]
    fn get_feature_value_as_float_rejects_a_feature_without_a_value() {
        let mut example = RankerExample::default();
        example
            .features
            .insert("unset".to_string(), Feature::NotSet);
        let mut value = 5.0f32;
        assert!(!get_feature_value_as_float("unset", &example, &mut value));
        assert_eq!(value, 5.0);
    }
}
