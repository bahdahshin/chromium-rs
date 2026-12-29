// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/crowdsourcing/server_prediction_overrides.{h,cc}`.
//!
//! Parses the manual overrides of server predictions, in the spec format and in
//! the JSON format.
//!
//! Differences from the C++: the error values are fixed texts. The C++ returns
//! the JSON parser's own error message for a JSON syntax error; this port returns
//! "JSON parsing failed" for it, with the same success and failure behaviour.

use std::collections::{BTreeMap, VecDeque};

use chromium_base::strings::{base64_decode_forgiving, string_to_int};
use chromium_base::value::{JsonOptions, Value};
use chromium_proto::components::autofill::core::browser::proto::api_v1::{
    AutofillQueryResponse_FormSuggestion_FieldSuggestion,
    AutofillQueryResponse_FormSuggestion_FieldSuggestion_FieldPrediction,
    AutofillQueryResponse_FormSuggestion_FieldSuggestion_FieldPrediction_Source,
};
use chromium_proto::components::autofill::core::browser::proto::server::{
    FormatString, FormatString_Type,
};
use components_autofill_s4::field_types::type_name_to_field_type;
use components_autofill_s8::signatures::{FieldSignature, FormSignature};

/// `ServerPredictionOverrideKey`: a form signature and a field signature.
pub type ServerPredictionOverrideKey = (FormSignature, FieldSignature);

/// `ServerPredictionOverrides`: for each key, the suggestions in the order that
/// they match the fields of that key.
pub type ServerPredictionOverrides =
    BTreeMap<ServerPredictionOverrideKey, VecDeque<FieldSuggestion>>;

type FieldSuggestion = AutofillQueryResponse_FormSuggestion_FieldSuggestion;
type FieldPrediction = AutofillQueryResponse_FormSuggestion_FieldSuggestion_FieldPrediction;

/// `OverrideFormat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverrideFormat {
    /// `override1-override2-...`, where each override is
    /// `formsignature_fieldsignature_typeprediction1_...`. See the C++ header for
    /// the matching rules, which this port follows.
    Spec,
    /// A base64 string of a JSON object of the form
    /// `{ "<form>": { "<field>": [ { "predictions": [...], ... } ] } }`.
    Json,
}

const SEPARATOR_LEVEL_0: char = '-';
const SEPARATOR_LEVEL_1: char = '_';

fn parse_form_signature(s: &str) -> Result<FormSignature, String> {
    match string_to_int::<u64>(s) {
        Some(value) => Ok(FormSignature::new(value)),
        None => Err(format!("unable to parse form signature: {s}")),
    }
}

fn parse_field_signature(s: &str) -> Result<FieldSignature, String> {
    match string_to_int::<u32>(s) {
        Some(value) => Ok(FieldSignature::new(value)),
        None => Err(format!("unable to parse field signature: {s}")),
    }
}

/// `CreatePrediction`: a manual override of the type `field_type`.
fn create_prediction(field_type: i32) -> FieldPrediction {
    FieldPrediction {
        r#type: Some(field_type),
        r#override: Some(true),
        source: Some(
            AutofillQueryResponse_FormSuggestion_FieldSuggestion_FieldPrediction_Source::SOURCE_MANUAL_OVERRIDE,
        ),
        unknown_fields: Vec::new(),
    }
}

/// `ParseSingleFieldTypePrediction`. Returns `None` if the text is not a number
/// that fits an `int32_t`.
fn parse_single_field_type_prediction(specification: &str) -> Option<FieldPrediction> {
    let field_type = string_to_int::<i32>(specification)?;
    Some(create_prediction(field_type))
}

/// `ParseFieldTypePredictions`.
fn parse_field_type_predictions(
    field_signature: FieldSignature,
    specifications: &[&str],
) -> Result<FieldSuggestion, String> {
    let mut result = FieldSuggestion::default();
    for spec in specifications {
        let Some(prediction) = parse_single_field_type_prediction(spec) else {
            return Err(format!("unable to parse field prediction: {spec}"));
        };
        result.predictions.push(prediction);
    }
    result.field_signature = Some(field_signature.value());
    Ok(result)
}

/// `ParseSingleServerPredictionOverride`.
fn parse_single_server_prediction_override(
    specification: &str,
) -> Result<(ServerPredictionOverrideKey, FieldSuggestion), String> {
    let spec_split: Vec<&str> = specification.split(SEPARATOR_LEVEL_1).collect();
    if spec_split.len() < 2 {
        return Err(format!(
            "expected string of form formsignature_fieldsignature[_serverprediction1]..., \
             but received: {specification}"
        ));
    }
    let form_signature = parse_form_signature(spec_split[0])?;
    let field_signature = parse_field_signature(spec_split[1])?;
    let suggestion = parse_field_type_predictions(field_signature, &spec_split[2..])?;
    Ok(((form_signature, field_signature), suggestion))
}

/// `ParseServerPredictionOverrideJson`.
fn parse_server_prediction_override_json(
    value: &Value,
) -> Result<ServerPredictionOverrides, String> {
    let mut result = ServerPredictionOverrides::new();
    // { "<form_signature>": <form_value> }
    let Value::Dict(forms) = value else {
        return Err("JSON value must be dict".to_owned());
    };
    for (form_signature_string, form_value) in forms {
        let form_signature = parse_form_signature(form_signature_string)?;
        // { "<form_signature>": { "<field_signature>": <field_value> } }
        let Value::Dict(fields) = form_value else {
            return Err("form_value must be a dict".to_owned());
        };
        for (field_signature_string, field_value) in fields {
            let field_signature = parse_field_signature(field_signature_string)?;
            let Value::List(suggestions) = field_value else {
                return Err("field_value must be a list".to_owned());
            };
            // Each entry of the list is one suggestion for this key.
            for suggestion_value in suggestions {
                let Value::Dict(suggestion_dict) = suggestion_value else {
                    return Err("suggestion_value must be a dict".to_owned());
                };
                let mut suggestion = FieldSuggestion::default();
                if let Some(Value::List(predictions)) = suggestion_dict.get("predictions") {
                    for prediction in predictions {
                        if let Value::Int(raw_field_type) = prediction {
                            suggestion
                                .predictions
                                .push(create_prediction(*raw_field_type));
                        } else if let Value::String(type_name) = prediction {
                            let field_type = type_name_to_field_type(type_name);
                            suggestion
                                .predictions
                                .push(create_prediction(field_type as i32));
                        }
                    }
                }
                if let Some(Value::String(format_string_type)) =
                    suggestion_dict.get("format_string_type")
                {
                    if let Some(type_value) = parse_format_string_type(format_string_type) {
                        suggestion
                            .format_string
                            .get_or_insert_with(FormatString::default)
                            .r#type = Some(type_value);
                    }
                }
                if let Some(Value::String(format_string)) = suggestion_dict.get("format_string") {
                    suggestion
                        .format_string
                        .get_or_insert_with(FormatString::default)
                        .format_string = Some(format_string.clone());
                }
                result
                    .entry((form_signature, field_signature))
                    .or_default()
                    .push_back(suggestion);
            }
        }
    }
    Ok(result)
}

/// `FormatString_Type_Parse`: the enum value with the given name.
fn parse_format_string_type(name: &str) -> Option<FormatString_Type> {
    [
        FormatString_Type::DATE,
        FormatString_Type::AFFIX,
        FormatString_Type::FLIGHT_NUMBER,
        FormatString_Type::ICU_DATE,
    ]
    .into_iter()
    .find(|candidate| candidate.name() == name)
}

/// `ParseServerPredictionOverrides`.
///
/// Returns the error text of the first override that does not parse. Nothing is
/// returned for a partly valid input.
pub fn parse_server_prediction_overrides(
    overrides_as_string: &str,
    format: OverrideFormat,
) -> Result<ServerPredictionOverrides, String> {
    match format {
        OverrideFormat::Spec => {
            let mut result = ServerPredictionOverrides::new();
            // `SplitString` of an empty string gives no pieces.
            if overrides_as_string.is_empty() {
                return Ok(result);
            }
            for spec_override in overrides_as_string.split(SEPARATOR_LEVEL_0) {
                let (key, suggestion) = parse_single_server_prediction_override(spec_override)?;
                result.entry(key).or_default().push_back(suggestion);
            }
            Ok(result)
        }
        OverrideFormat::Json => {
            let Some(json_bytes) = base64_decode_forgiving(overrides_as_string) else {
                return Err("Base64Decode() failed".to_owned());
            };
            let Ok(json) = std::str::from_utf8(&json_bytes) else {
                return Err("JSON parsing failed".to_owned());
            };
            let Some(overrides) = Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS)
            else {
                return Err("JSON parsing failed".to_owned());
            };
            parse_server_prediction_override_json(&overrides)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(value: u64) -> FormSignature {
        FormSignature::new(value)
    }

    fn field(value: u32) -> FieldSignature {
        FieldSignature::new(value)
    }

    fn manual(field_type: i32) -> FieldPrediction {
        create_prediction(field_type)
    }

    fn types(suggestion: &FieldSuggestion) -> Vec<Option<i32>> {
        suggestion.predictions.iter().map(|p| p.r#type).collect()
    }

    #[test]
    fn accepts_empty_input() {
        let result = parse_server_prediction_overrides("", OverrideFormat::Spec);
        assert!(result.expect("valid").is_empty());
        let result = parse_server_prediction_overrides("--", OverrideFormat::Spec);
        let error = result.expect_err("two empty overrides are malformed");
        assert!(error.starts_with("expected string of form formsignature_fieldsignature"));
    }

    #[test]
    fn does_not_accept_malformed_form_signatures() {
        let error = parse_server_prediction_overrides(
            "10011880710453506489234_123_2",
            OverrideFormat::Spec,
        )
        .expect_err("form signature overflows u64");
        assert!(error.starts_with("unable to parse form signature"));
        let error = parse_server_prediction_overrides("2342343a_123_4", OverrideFormat::Spec)
            .expect_err("form signature is not a number");
        assert!(error.starts_with("unable to parse form signature"));
    }

    #[test]
    fn does_not_accept_malformed_field_signatures() {
        let error =
            parse_server_prediction_overrides("10011880710453534_asd_5", OverrideFormat::Spec)
                .expect_err("field signature is not a number");
        assert!(error.starts_with("unable to parse field signature"));
        let error = parse_server_prediction_overrides(
            "10011880710453534_123123123123_5",
            OverrideFormat::Spec,
        )
        .expect_err("field signature overflows u32");
        assert!(error.starts_with("unable to parse field signature"));
    }

    #[test]
    fn requires_overrides_to_have_at_least_two_entries() {
        let error =
            parse_server_prediction_overrides("10011880710453534_234_3-2", OverrideFormat::Spec)
                .expect_err("override `2` has one entry");
        assert!(error.starts_with("expected string of form formsignature_fieldsignature"));
        let error = parse_server_prediction_overrides("asd", OverrideFormat::Spec)
            .expect_err("override `asd` has one entry");
        assert!(error.starts_with("expected string of form formsignature_fieldsignature"));
    }

    #[test]
    fn does_not_accept_malformed_field_predictions() {
        let error =
            parse_server_prediction_overrides("10011880710453534_456545_a", OverrideFormat::Spec)
                .expect_err("prediction is not a number");
        assert!(error.starts_with("unable to parse field prediction"));
        let error = parse_server_prediction_overrides(
            "2342343465465_123123123_3456565656556565",
            OverrideFormat::Spec,
        )
        .expect_err("prediction overflows i32");
        assert!(error.starts_with("unable to parse field prediction"));
    }

    #[test]
    fn parses_well_formed_overrides_correctly() {
        let overrides = parse_server_prediction_overrides(
            "10011880710453506489_1654523497_3-10011880710453506489_1564345998_5-\
             10011880710453506489_1900909900_9_100-13453454354354545026_2001230230_7",
            OverrideFormat::Spec,
        )
        .expect("valid");
        assert_eq!(overrides.len(), 4);
        let k1 = (form(10011880710453506489), field(1654523497));
        let k2 = (form(10011880710453506489), field(1564345998));
        let k3 = (form(10011880710453506489), field(1900909900));
        let k4 = (form(13453454354354545026), field(2001230230));
        for key in [k1, k2, k3, k4] {
            let suggestions = &overrides[&key];
            assert_eq!(suggestions.len(), 1);
            assert_eq!(suggestions[0].field_signature, Some(key.1.value()));
        }
        assert_eq!(types(&overrides[&k1][0]), vec![Some(3)]);
        assert_eq!(types(&overrides[&k2][0]), vec![Some(5)]);
        assert_eq!(types(&overrides[&k3][0]), vec![Some(9), Some(100)]);
        assert_eq!(types(&overrides[&k4][0]), vec![Some(7)]);
        assert_eq!(overrides[&k1][0].predictions[0], manual(3));
    }

    #[test]
    fn accepts_identical_form_and_field_signatures() {
        let overrides = parse_server_prediction_overrides(
            "10011880710453506489_1654523497_3-10011880710453506489_1654523497_8",
            OverrideFormat::Spec,
        )
        .expect("valid");
        let key = (form(10011880710453506489), field(1654523497));
        assert_eq!(overrides.len(), 1);
        let suggestions = &overrides[&key];
        assert_eq!(suggestions.len(), 2);
        assert!(suggestions
            .iter()
            .all(|s| s.field_signature == Some(1654523497)));
        assert_eq!(types(&suggestions[0]), vec![Some(3)]);
        assert_eq!(types(&suggestions[1]), vec![Some(8)]);
    }

    #[test]
    fn accepts_missing_prediction_fields() {
        let overrides = parse_server_prediction_overrides(
            "10011880710453506489_1654523497_3-10011880710453506489_1654523497_8-\
             10011880710453506489_1654523497",
            OverrideFormat::Spec,
        )
        .expect("valid");
        let key = (form(10011880710453506489), field(1654523497));
        assert_eq!(overrides.len(), 1);
        let suggestions = &overrides[&key];
        assert_eq!(suggestions.len(), 3);
        assert!(suggestions
            .iter()
            .all(|s| s.field_signature == Some(1654523497)));
        assert_eq!(types(&suggestions[0]), vec![Some(3)]);
        assert_eq!(types(&suggestions[1]), vec![Some(8)]);
        assert!(suggestions[2].predictions.is_empty());
    }

    #[test]
    fn json() {
        let original_json = r#"
    {
      "12345": {
        "123": [
          { "predictions": ["PASSPORT_NUMBER"] },
          { "predictions": ["PASSPORT_EXPIRATION_DATE"],
            "format_string_type": "DATE",
            "format_string": "DD/MM/YYYY" }
        ]
      },
      "67890": {
        "123": [
          { "predictions": ["NAME_FIRST", "PASSPORT_NUMBER"] },
          { "predictions": ["NAME_LAST", "PASSPORT_NUMBER"] }
        ],
        "456": [
          { "predictions": ["ADDRESS_HOME_COUNTRY", 170] }
        ]
      }
    }
  "#;
        let base64_json = chromium_base::strings::base64_encode(original_json.as_bytes());
        let overrides = parse_server_prediction_overrides(&base64_json, OverrideFormat::Json)
            .expect("valid json");
        assert_eq!(overrides.len(), 3);

        let first = &overrides[&(form(12345), field(123))];
        assert_eq!(first.len(), 2);
        assert_eq!(
            types(&first[0]),
            vec![Some(type_name_to_field_type("PASSPORT_NUMBER") as i32)]
        );
        assert!(first[0].format_string.is_none());
        assert_eq!(
            types(&first[1]),
            vec![Some(
                type_name_to_field_type("PASSPORT_EXPIRATION_DATE") as i32
            )]
        );
        let format = first[1].format_string.as_ref().expect("format string");
        assert_eq!(format.r#type, Some(FormatString_Type::DATE));
        assert_eq!(format.format_string.as_deref(), Some("DD/MM/YYYY"));

        let names = &overrides[&(form(67890), field(123))];
        assert_eq!(names.len(), 2);
        assert_eq!(
            types(&names[0]),
            vec![
                Some(type_name_to_field_type("NAME_FIRST") as i32),
                Some(type_name_to_field_type("PASSPORT_NUMBER") as i32),
            ]
        );
        assert!(names[0].format_string.is_none());
        assert!(names[1].format_string.is_none());

        let country = &overrides[&(form(67890), field(456))];
        assert_eq!(
            types(&country[0]),
            vec![
                Some(type_name_to_field_type("ADDRESS_HOME_COUNTRY") as i32),
                Some(170),
            ]
        );
        assert!(country[0].format_string.is_none());
    }
}
