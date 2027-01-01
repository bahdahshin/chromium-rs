// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/power/ml/smart_dim/ml_agent_util.{h,cc}`: reads the
//! metadata of the smart dim model from its JSON description.
//!
//! The C++ writes its results through output parameters and clears them on
//! failure. Here the function returns the metadata, or `None`.
//!
//! ## Differences from the C++
//! - A `root` that is not a dictionary gives `None`: the C++ `CHECK` on it is
//!   not a panic here.
//! - The `DVLOG` messages are not logged.

use std::collections::BTreeMap;

use chromium_base::value::Value;

/// `kSmartDimInputNodeName`.
pub const SMART_DIM_INPUT_NODE_NAME: &str = "input";
/// `kSmartDimOutputNodeName`.
pub const SMART_DIM_OUTPUT_NODE_NAME: &str = "output";

/// The metadata that `ParseMetaInfoFromJsonObject` reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SmartDimMetaInfo {
    /// `metrics_model_name`.
    pub metrics_model_name: String,
    /// `dim_threshold`.
    pub dim_threshold: f64,
    /// `expected_feature_size`.
    pub expected_feature_size: usize,
    /// The node name of the input tensor and its node number.
    pub inputs: BTreeMap<String, i32>,
    /// The node name of the output tensor and its node number.
    pub outputs: BTreeMap<String, i32>,
}

/// `PopulateMapFromNamesAndNodes`: the single name maps to the single node,
/// which must be an integer.
fn populate_map_from_names_and_nodes(
    names: &[&str],
    nodes: &[Value],
) -> Option<BTreeMap<String, i32>> {
    let [name] = names else {
        return None;
    };
    let [Value::Int(node)] = nodes else {
        return None;
    };
    let mut name_2_node_map = BTreeMap::new();
    name_2_node_map.insert((*name).to_owned(), *node);
    Some(name_2_node_map)
}

/// `ParseMetaInfoFromJsonObject`: the metadata of the model in `root`, or
/// `None` if `root` is not a dictionary or a field is missing or malformed.
pub fn parse_meta_info_from_json_object(root: &Value) -> Option<SmartDimMetaInfo> {
    let root_dict = root.as_dict()?;

    let metrics_model_name = root_dict
        .get("metrics_model_name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty());
    let dim_threshold = root_dict.get("threshold").and_then(Value::as_double);
    let expected_feature_size = root_dict
        .get("expected_feature_size")
        .and_then(Value::as_int);

    let (Some(metrics_model_name), Some(dim_threshold), Some(expected_feature_size)) =
        (metrics_model_name, dim_threshold, expected_feature_size)
    else {
        // metadata_json missing expected field(s).
        return None;
    };

    let input_nodes = root_dict.get("input_nodes").and_then(Value::as_list);
    let output_nodes = root_dict.get("output_nodes").and_then(Value::as_list);

    let (Some(input_nodes), Some(output_nodes)) = (input_nodes, output_nodes) else {
        // Failed to load inputs and outputs maps from metadata_json.
        return None;
    };
    let inputs = populate_map_from_names_and_nodes(&[SMART_DIM_INPUT_NODE_NAME], input_nodes)?;
    let outputs = populate_map_from_names_and_nodes(&[SMART_DIM_OUTPUT_NODE_NAME], output_nodes)?;

    Some(SmartDimMetaInfo {
        metrics_model_name: metrics_model_name.to_owned(),
        dim_threshold,
        // The C++ `static_cast<size_t>(int)`: a negative value wraps.
        expected_feature_size: expected_feature_size as usize,
        inputs,
        outputs,
    })
}

#[cfg(test)]
mod tests {
    use chromium_base::value::{JsonOptions, Value};

    use super::*;

    /// `valid_model_metadata.json`. The file is not in the source tree, so
    /// the test data is written here with the values the test checks.
    const VALID_MODEL_METADATA: &str = r#"{
        // Comments are allowed, as JSON_PARSE_CHROMIUM_EXTENSIONS allows.
        "metrics_model_name": "SmartDimModel",
        "threshold": 0.7,
        "expected_feature_size": 343,
        "input_nodes": [3],
        "output_nodes": [5]
    }"#;

    /// `invalid_model_metadata.json`. Not in the source tree either: the
    /// document here lacks the required fields.
    const INVALID_MODEL_METADATA: &str = r#"{
        "metrics_model_name": "",
        "input_nodes": [3, 4],
        "output_nodes": [5]
    }"#;

    fn read(text: &str) -> Value {
        Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS).expect("valid JSON")
    }

    #[test]
    fn parse_invalid_metadata() {
        let root = read(INVALID_MODEL_METADATA);
        let parsed = parse_meta_info_from_json_object(&root);
        assert!(parsed.is_none());
        // The C++ output parameters are cleared on failure.
        let cleared = parsed.unwrap_or_default();
        assert_eq!(cleared.expected_feature_size, 0);
        assert_eq!(cleared.metrics_model_name, "");
        assert_eq!(cleared.dim_threshold, 0.0);
        assert_eq!(cleared.inputs.len(), 0);
        assert_eq!(cleared.outputs.len(), 0);
    }

    #[test]
    fn parse_valid_metadata() {
        let root = read(VALID_MODEL_METADATA);
        let parsed = parse_meta_info_from_json_object(&root).expect("valid metadata");
        assert_eq!(parsed.expected_feature_size, 343);
        assert_eq!(parsed.metrics_model_name, "SmartDimModel");
        assert_eq!(parsed.dim_threshold, 0.7);
        assert_eq!(parsed.inputs, BTreeMap::from([("input".to_owned(), 3)]));
        assert_eq!(parsed.outputs, BTreeMap::from([("output".to_owned(), 5)]));
    }

    #[test]
    fn root_that_is_not_a_dictionary_is_rejected() {
        assert!(parse_meta_info_from_json_object(&Value::Int(1)).is_none());
    }
}
