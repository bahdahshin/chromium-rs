// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/experiment_overlay.{h,cc}`.
//!
//! The global `base::FeatureList` is passed explicitly as `Option<&FeatureList>`,
//! where `None` stands for "no feature list instance" (the C++ `GetInstance()`
//! returning null).

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::feature::FeatureList;
use chromium_base::strings::{base64url_decode, string_to_int, Base64UrlDecodePolicy};
use chromium_base::value::{Dict, Value};
use components_variations_s1::variations_features::{
    ENABLE_EXPERIMENT_OVERLAY, EXPERIMENT_OVERLAY_KILL_SWITCH,
};
use components_variations_s2::channel::Channel;
use components_variations_s3::processed_study::ProcessedStudy;
use components_variations_s3::version_wildcard::is_valid_feature_or_field_trial_name;

/// URL query parameter name for an encoded experiment overlay token.
pub const EXPERIMENT_OVERLAY_QUERY_PARAM: &str = "experiment_overlay";

const TRIGGER_VARIATION_ID_PREFIX: char = 't';
const FIELD_TRIAL_SEPARATOR: char = '/';

const CONFLICT_TYPE_KEY: &str = "type";
const CONFLICT_NAME_KEY: &str = "name";
const CONFLICT_DETAIL_KEY: &str = "detail";

/// Configuration for a provisioned experiment arm, including its feature
/// overrides, trial parameters, variation IDs, and optional layer target.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExperimentOverlayConfig {
    pub source: String,
    pub study_name: String,
    pub group_name: String,
    pub enable_features: Vec<String>,
    pub disable_features: Vec<String>,
    pub params: BTreeMap<String, String>,
    pub variation_ids: Vec<String>,
    pub layer: Option<LayerMemberSpec>,
}

/// `ExperimentOverlayConfig::LayerMemberSpec`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerMemberSpec {
    pub layer_id: u32,
    pub layer_member_id: u32,
}

impl ExperimentOverlayConfig {
    pub const CURRENT_PAYLOAD_VERSION: i32 = 1;
    pub const MAX_ENCODED_PAYLOAD_BYTES: usize = 8 * 1024;
    pub const DEFAULT_SOURCE: &'static str = "json";
    pub const KEY_VERSION: &'static str = "v";
    pub const KEY_SOURCE: &'static str = "src";
    pub const KEY_STUDY_NAME: &'static str = "s";
    pub const KEY_GROUP_NAME: &'static str = "g";
    pub const KEY_ENABLE_FEATURES: &'static str = "ef";
    pub const KEY_DISABLE_FEATURES: &'static str = "df";
    pub const KEY_PARAMS: &'static str = "p";
    pub const KEY_VARIATION_IDS: &'static str = "vid";
    pub const KEY_LAYER: &'static str = "l";
    pub const KEY_LAYER_ID: &'static str = "id";
    pub const KEY_LAYER_MEMBER_ID: &'static str = "m";

    /// Returns all feature names referenced by this configuration, sorted and
    /// without duplicates.
    pub fn get_all_referenced_features(&self) -> BTreeSet<String> {
        self.enable_features
            .iter()
            .chain(self.disable_features.iter())
            .cloned()
            .collect()
    }

    /// Serializes this configuration into a dictionary.
    pub fn to_dict(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            Self::KEY_VERSION.to_owned(),
            Value::Int(Self::CURRENT_PAYLOAD_VERSION),
        );
        let source = if self.source.is_empty() {
            Self::DEFAULT_SOURCE
        } else {
            self.source.as_str()
        };
        dict.insert(Self::KEY_SOURCE.to_owned(), Value::from(source));
        dict.insert(
            Self::KEY_STUDY_NAME.to_owned(),
            Value::from(self.study_name.as_str()),
        );
        dict.insert(
            Self::KEY_GROUP_NAME.to_owned(),
            Value::from(self.group_name.as_str()),
        );
        if !self.enable_features.is_empty() {
            dict.insert(
                Self::KEY_ENABLE_FEATURES.to_owned(),
                string_list(&self.enable_features),
            );
        }
        if !self.disable_features.is_empty() {
            dict.insert(
                Self::KEY_DISABLE_FEATURES.to_owned(),
                string_list(&self.disable_features),
            );
        }
        if !self.params.is_empty() {
            let params: Dict = self
                .params
                .iter()
                .map(|(key, val)| (key.clone(), Value::from(val.as_str())))
                .collect();
            dict.insert(Self::KEY_PARAMS.to_owned(), Value::Dict(params));
        }
        if !self.variation_ids.is_empty() {
            dict.insert(
                Self::KEY_VARIATION_IDS.to_owned(),
                string_list(&self.variation_ids),
            );
        }
        if let Some(layer) = self.layer {
            let mut layer_dict = Dict::new();
            // `static_cast<int>` in C++ also wraps for values above i32::MAX.
            layer_dict.insert(
                Self::KEY_LAYER_ID.to_owned(),
                Value::Int(layer.layer_id as i32),
            );
            layer_dict.insert(
                Self::KEY_LAYER_MEMBER_ID.to_owned(),
                Value::Int(layer.layer_member_id as i32),
            );
            dict.insert(Self::KEY_LAYER.to_owned(), Value::Dict(layer_dict));
        }
        dict
    }

    /// Deserializes `dict` into a validated configuration, or returns `None` if
    /// `dict` is malformed.
    pub fn from_dict(dict: &Dict) -> Option<ExperimentOverlayConfig> {
        // Require an explicit version so newer schemas are not misread as v1.
        if dict.get(Self::KEY_VERSION).and_then(Value::as_int)
            != Some(Self::CURRENT_PAYLOAD_VERSION)
        {
            return None;
        }
        let study_name = dict.get(Self::KEY_STUDY_NAME).and_then(Value::as_str)?;
        let group_name = dict.get(Self::KEY_GROUP_NAME).and_then(Value::as_str)?;
        if !is_valid_overlay_study_or_feature_name(study_name)
            || !is_valid_overlay_group_name(group_name)
        {
            return None;
        }

        let enable_features = extract_feature_name_list(dict, Self::KEY_ENABLE_FEATURES)?;
        let disable_features = extract_feature_name_list(dict, Self::KEY_DISABLE_FEATURES)?;
        let variation_ids = extract_string_list(dict, Self::KEY_VARIATION_IDS)?;
        if enable_features
            .iter()
            .any(|enabled| disable_features.contains(enabled))
        {
            return None;
        }

        let mut source = Self::DEFAULT_SOURCE.to_owned();
        if let Some(source_val) = dict.get(Self::KEY_SOURCE) {
            let source_str = source_val.as_str()?;
            if !source_str.is_empty() {
                source = source_str.to_owned();
            }
        }

        let mut config = ExperimentOverlayConfig {
            source,
            study_name: study_name.to_owned(),
            group_name: group_name.to_owned(),
            enable_features,
            disable_features,
            variation_ids,
            ..ExperimentOverlayConfig::default()
        };

        if let Some(params_val) = dict.get(Self::KEY_PARAMS) {
            let params_dict = params_val.as_dict()?;
            for (key, val) in params_dict {
                let val_str = val.as_str()?;
                if key.is_empty() {
                    return None;
                }
                config.params.insert(key.clone(), val_str.to_owned());
            }
        }

        let mut seen_variation_ids = BTreeSet::new();
        for raw_vid in &config.variation_ids {
            let parsed_vid = parse_experiment_overlay_variation_id(raw_vid)?;
            if !seen_variation_ids.insert(parsed_vid) {
                return None;
            }
        }

        if let Some(layer_val) = dict.get(Self::KEY_LAYER) {
            let layer_dict = layer_val.as_dict()?;
            let layer_id = layer_dict.get(Self::KEY_LAYER_ID).and_then(Value::as_int);
            let member_id = layer_dict
                .get(Self::KEY_LAYER_MEMBER_ID)
                .and_then(Value::as_int);
            match (layer_id, member_id) {
                (Some(layer_id), Some(member_id)) if layer_id > 0 && member_id > 0 => {
                    config.layer = Some(LayerMemberSpec {
                        layer_id: layer_id as u32,
                        layer_member_id: member_id as u32,
                    });
                }
                _ => return None,
            }
        }
        Some(config)
    }
}

/// `ExperimentOverlayConflict`: a competing flag or study that was suppressed
/// or skipped for the active `ExperimentOverlayConfig`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExperimentOverlayConflict {
    /// Category of the suppressed flag or Variations study.
    pub conflict_type: ConflictType,
    /// Internal name of the conflicting `chrome://flags` entry or study name.
    pub conflicting_name: String,
    /// Optional context for the conflict, such as a `STATE_*` label, overlapping
    /// feature name, or layer identifier.
    pub reason_detail: String,
}

/// `ExperimentOverlayConflict::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictType {
    /// A conflicting `chrome://flags` entry was stashed and disabled.
    ChromeFlags,
    /// A study with the same name in the Variations seed was overridden.
    SeedSameStudy,
    /// A Variations seed study with an overlapping feature was diverted.
    SeedFeatureOverlap,
    /// A Variations seed study on another member of the same layer was skipped.
    SeedLayerConflict,
}

impl ExperimentOverlayConflict {
    /// Canonical `reason_detail` state labels for conflicting `chrome://flags`
    /// entries and pre-existing feature overrides.
    pub const STATE_ENABLED: &'static str = "Enabled";
    pub const STATE_DISABLED: &'static str = "Disabled";
    pub const TYPE_CHROME_FLAGS: &'static str = "chrome_flags";
    pub const TYPE_SEED_SAME_STUDY: &'static str = "seed_same_study";
    pub const TYPE_SEED_FEATURE_OVERLAP: &'static str = "seed_feature_overlap";
    pub const TYPE_SEED_LAYER_CONFLICT: &'static str = "seed_layer_conflict";

    pub fn new(
        conflict_type: ConflictType,
        conflicting_name: impl Into<String>,
        reason_detail: impl Into<String>,
    ) -> Self {
        Self {
            conflict_type,
            conflicting_name: conflicting_name.into(),
            reason_detail: reason_detail.into(),
        }
    }

    /// Returns the serialized string identifier for `conflict_type`.
    pub fn type_to_string(conflict_type: ConflictType) -> &'static str {
        match conflict_type {
            ConflictType::ChromeFlags => Self::TYPE_CHROME_FLAGS,
            ConflictType::SeedSameStudy => Self::TYPE_SEED_SAME_STUDY,
            ConflictType::SeedFeatureOverlap => Self::TYPE_SEED_FEATURE_OVERLAP,
            ConflictType::SeedLayerConflict => Self::TYPE_SEED_LAYER_CONFLICT,
        }
    }

    /// Parses `type_str` into a [`ConflictType`], or returns `None` if
    /// unrecognized.
    pub fn type_from_string(type_str: &str) -> Option<ConflictType> {
        match type_str {
            Self::TYPE_CHROME_FLAGS => Some(ConflictType::ChromeFlags),
            Self::TYPE_SEED_SAME_STUDY => Some(ConflictType::SeedSameStudy),
            Self::TYPE_SEED_FEATURE_OVERLAP => Some(ConflictType::SeedFeatureOverlap),
            Self::TYPE_SEED_LAYER_CONFLICT => Some(ConflictType::SeedLayerConflict),
            _ => None,
        }
    }

    /// Serializes this conflict entry into a dictionary, omitting `detail` when
    /// `reason_detail` is empty.
    pub fn to_dict(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            CONFLICT_TYPE_KEY.to_owned(),
            Value::from(Self::type_to_string(self.conflict_type)),
        );
        dict.insert(
            CONFLICT_NAME_KEY.to_owned(),
            Value::from(self.conflicting_name.as_str()),
        );
        if !self.reason_detail.is_empty() {
            dict.insert(
                CONFLICT_DETAIL_KEY.to_owned(),
                Value::from(self.reason_detail.as_str()),
            );
        }
        dict
    }

    /// Deserializes `dict` into a conflict entry, or returns `None` if `type` is
    /// missing or unrecognized, `name` is missing or empty, or `detail` is
    /// present with a non-string value.
    pub fn from_dict(dict: &Dict) -> Option<ExperimentOverlayConflict> {
        let type_str = dict.get(CONFLICT_TYPE_KEY).and_then(Value::as_str)?;
        let name_str = dict.get(CONFLICT_NAME_KEY).and_then(Value::as_str)?;
        if name_str.is_empty() {
            return None;
        }
        let parsed_type = Self::type_from_string(type_str)?;
        let detail = match dict.get(CONFLICT_DETAIL_KEY) {
            None => "",
            Some(detail_val) => detail_val.as_str()?,
        };
        Some(ExperimentOverlayConflict::new(
            parsed_type,
            name_str,
            detail,
        ))
    }
}

/// Returns whether experiment overlays are permitted on `channel`.
pub fn is_experiment_overlay_allowed(channel: Channel) -> bool {
    match channel {
        Channel::Unknown | Channel::Canary | Channel::Dev => true,
        Channel::Beta | Channel::Stable => false,
    }
}

/// Returns whether the experiment overlay feature is enabled. `features` is
/// `None` when there is no feature list instance.
pub fn is_experiment_overlay_feature_enabled(features: Option<&FeatureList>) -> bool {
    let Some(features) = features else {
        return false;
    };
    features.is_enabled(&ENABLE_EXPERIMENT_OVERLAY)
        && !features.is_enabled(&EXPERIMENT_OVERLAY_KILL_SWITCH)
}

/// Parses a variation ID string (with an optional `'t'` trigger prefix) into a
/// positive integer, or returns `None` if invalid.
pub fn parse_experiment_overlay_variation_id(raw_id: &str) -> Option<i32> {
    if raw_id.is_empty() {
        return None;
    }
    let digits = raw_id
        .strip_prefix(TRIGGER_VARIATION_ID_PREFIX)
        .unwrap_or(raw_id);
    // Require ASCII digits so a leading '+' is rejected.
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    string_to_int::<i32>(digits).filter(|parsed_id| *parsed_id > 0)
}

/// Decodes and validates a Base64URL-encoded experiment overlay payload, or
/// returns `None` if `encoded_payload` is invalid. Padded and unpadded tokens
/// are accepted. The payload must be at most
/// [`ExperimentOverlayConfig::MAX_ENCODED_PAYLOAD_BYTES`] bytes, use only the
/// Base64URL alphabet, decode to strict UTF-8 JSON, and satisfy
/// [`ExperimentOverlayConfig::from_dict`].
pub fn decode_experiment_overlay_payload(encoded_payload: &str) -> Option<ExperimentOverlayConfig> {
    if encoded_payload.is_empty()
        || encoded_payload.len() > ExperimentOverlayConfig::MAX_ENCODED_PAYLOAD_BYTES
    {
        return None;
    }
    // Accept both padded and unpadded tokens from external producers.
    let json_bytes = base64url_decode(encoded_payload, Base64UrlDecodePolicy::IgnorePadding)?;
    let json = String::from_utf8(json_bytes).ok()?;
    let Value::Dict(dict) = Value::from_json(&json)? else {
        return None;
    };
    ExperimentOverlayConfig::from_dict(&dict)
}

fn string_list(values: &[String]) -> Value {
    Value::List(
        values
            .iter()
            .map(|value| Value::from(value.as_str()))
            .collect(),
    )
}

/// `IsAsciiPrintable` on one byte: `' '` to `'~'`.
fn is_ascii_printable(c: u8) -> bool {
    (b' '..=b'~').contains(&c)
}

/// Returns whether `name` is non-empty printable ASCII without '/'.
fn is_valid_overlay_name_base(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(is_ascii_printable)
        && !name.contains(FIELD_TRIAL_SEPARATOR)
}

fn is_valid_overlay_study_or_feature_name(name: &str) -> bool {
    is_valid_overlay_name_base(name) && is_valid_feature_or_field_trial_name(name)
}

fn is_valid_overlay_group_name(name: &str) -> bool {
    is_valid_overlay_name_base(name) && ProcessedStudy::is_valid_experiment_name(name)
}

/// Prevents an overlay from overriding its own opt-in or kill-switch flags.
fn is_disallowed_overlay_feature_name(feature_name: &str) -> bool {
    feature_name == ENABLE_EXPERIMENT_OVERLAY.name
        || feature_name == EXPERIMENT_OVERLAY_KILL_SWITCH.name
}

/// Extracts an optional list of non-empty strings at `key`, returning an empty
/// vector when absent, or `None` if malformed.
fn extract_string_list(dict: &Dict, key: &str) -> Option<Vec<String>> {
    let Some(value) = dict.get(key) else {
        return Some(Vec::new());
    };
    let list = value.as_list()?;
    list.iter()
        .map(|item| match item.as_str() {
            Some(text) if !text.is_empty() => Some(text.to_owned()),
            _ => None,
        })
        .collect()
}

/// Extracts unique, valid feature names at `key`, rejecting control flags and
/// duplicates (duplicate overrides on one trial fail registration).
fn extract_feature_name_list(dict: &Dict, key: &str) -> Option<Vec<String>> {
    let features = extract_string_list(dict, key)?;
    let mut seen_features = BTreeSet::new();
    for feature in &features {
        if !is_valid_overlay_study_or_feature_name(feature)
            || is_disallowed_overlay_feature_name(feature)
            || !seen_features.insert(feature.as_str())
        {
            return None;
        }
    }
    Some(features)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_STUDY_NAME: &str = "AIFuseboxIOSModelPicker";
    const TEST_GROUP_NAME: &str = "Enabled_Arm2";
    const TEST_SOURCE: &str = "finch_gcl";
    const TEST_FEATURE_NAME: &str = "OverlayTestFeature";
    const PARAM_MODEL_TIER: &str = "model_tier";
    const PARAM_VALUE_PRO: &str = "pro";
    const PARAM_MAX_ITEMS: &str = "max_items";
    const PARAM_VALUE_FOUR: &str = "4";
    const TEST_VARIATION_ID: &str = "3391024";
    const TEST_TRIGGER_VARIATION_ID: &str = "t3391025";
    const CONFLICT_FEATURE_NAME: &str = "ConflictFeature";
    const CONFLICTING_FLAG_NAME: &str = "some-flag-name";
    const COMPETING_FEATURE_STUDY_NAME: &str = "CompetingOmniboxStudy";
    const TEST_LAYER_ID: u32 = 42;
    const PINNED_MEMBER_ID: u32 = 1;

    /// A feature that the overlay may override. Not one of the variations
    /// features, so it is not gated by them.
    const UNEXPOSED_TEST_FEATURE_A: chromium_base::feature::Feature =
        chromium_base::feature::Feature {
            name: "ExperimentOverlayUnexposedTestFeatureA",
            enabled_by_default: false,
        };
    const UNEXPOSED_TEST_FEATURE_B: chromium_base::feature::Feature =
        chromium_base::feature::Feature {
            name: "ExperimentOverlayUnexposedTestFeatureB",
            enabled_by_default: true,
        };

    const FULL_WIRE_PAYLOAD: &str = r#"{
  "v": 1, "src": "finch_gcl", "s": "AIFuseboxIOSModelPicker",
  "g": "Enabled_Arm2", "ef": ["FeatureA"], "df": ["FeatureB"],
  "p": {"max_items": "4"}, "vid": ["3391024", "t3391025"],
  "l": {"id": 42, "m": 1}
}"#;

    /// `EncodeExperimentOverlayPayloadForTesting` of `variations_test_utils.cc`:
    /// the compact JSON of `ToDict()`, Base64URL without padding.
    fn encode_for_testing(config: &ExperimentOverlayConfig) -> String {
        chromium_base::strings::base64url_encode(
            Value::Dict(config.to_dict()).to_json().as_bytes(),
            false,
        )
    }

    /// Encodes a raw JSON string into an unpadded Base64URL token.
    fn encode_wire_json_payload(raw_json: &str) -> String {
        chromium_base::strings::base64url_encode(raw_json.as_bytes(), false)
    }

    fn parse_dict(json: &str) -> Dict {
        match Value::from_json(json) {
            Some(Value::Dict(dict)) => dict,
            other => panic!("not a dictionary: {other:?}"),
        }
    }

    fn string_list_value(values: &[&str]) -> Value {
        Value::List(values.iter().map(|v| Value::from(*v)).collect())
    }

    /// Returns the smallest valid overlay payload dictionary.
    fn create_minimal_payload_dict() -> Dict {
        let mut dict = Dict::new();
        dict.insert("v".to_owned(), Value::Int(1));
        dict.insert("s".to_owned(), Value::from(TEST_STUDY_NAME));
        dict.insert("g".to_owned(), Value::from(TEST_GROUP_NAME));
        dict
    }

    fn config_with_json(json: &str) -> Option<ExperimentOverlayConfig> {
        ExperimentOverlayConfig::from_dict(&parse_dict(json))
    }

    #[test]
    fn encode_and_decode_payload_round_trip() {
        let config = ExperimentOverlayConfig {
            source: TEST_SOURCE.to_owned(),
            study_name: TEST_STUDY_NAME.to_owned(),
            group_name: TEST_GROUP_NAME.to_owned(),
            enable_features: vec![UNEXPOSED_TEST_FEATURE_A.name.to_owned()],
            disable_features: vec![UNEXPOSED_TEST_FEATURE_B.name.to_owned()],
            params: BTreeMap::from([
                (PARAM_MODEL_TIER.to_owned(), PARAM_VALUE_PRO.to_owned()),
                (PARAM_MAX_ITEMS.to_owned(), PARAM_VALUE_FOUR.to_owned()),
            ]),
            variation_ids: vec![
                TEST_VARIATION_ID.to_owned(),
                TEST_TRIGGER_VARIATION_ID.to_owned(),
            ],
            layer: Some(LayerMemberSpec {
                layer_id: TEST_LAYER_ID,
                layer_member_id: PINNED_MEMBER_ID,
            }),
        };
        let encoded = encode_for_testing(&config);
        assert!(!encoded.is_empty());
        let decoded = decode_experiment_overlay_payload(&encoded);
        assert_eq!(decoded, Some(config));
    }

    #[test]
    fn decodes_canonical_wire_json_payload() {
        let mut wire = Dict::new();
        wire.insert("v".to_owned(), Value::Int(1));
        wire.insert("src".to_owned(), Value::from(TEST_SOURCE));
        wire.insert("s".to_owned(), Value::from(TEST_STUDY_NAME));
        wire.insert("g".to_owned(), Value::from(TEST_GROUP_NAME));
        wire.insert(
            "ef".to_owned(),
            string_list_value(&[TEST_FEATURE_NAME, UNEXPOSED_TEST_FEATURE_A.name]),
        );
        wire.insert("df".to_owned(), string_list_value(&[CONFLICT_FEATURE_NAME]));
        wire.insert(
            "p".to_owned(),
            Value::Dict(Dict::from([(
                PARAM_MODEL_TIER.to_owned(),
                Value::from(PARAM_VALUE_PRO),
            )])),
        );
        wire.insert(
            "vid".to_owned(),
            string_list_value(&[TEST_VARIATION_ID, TEST_TRIGGER_VARIATION_ID]),
        );
        wire.insert(
            "l".to_owned(),
            Value::Dict(Dict::from([
                ("id".to_owned(), Value::Int(TEST_LAYER_ID as i32)),
                ("m".to_owned(), Value::Int(PINNED_MEMBER_ID as i32)),
            ])),
        );
        let expected = ExperimentOverlayConfig {
            source: TEST_SOURCE.to_owned(),
            study_name: TEST_STUDY_NAME.to_owned(),
            group_name: TEST_GROUP_NAME.to_owned(),
            enable_features: vec![
                TEST_FEATURE_NAME.to_owned(),
                UNEXPOSED_TEST_FEATURE_A.name.to_owned(),
            ],
            disable_features: vec![CONFLICT_FEATURE_NAME.to_owned()],
            params: BTreeMap::from([(PARAM_MODEL_TIER.to_owned(), PARAM_VALUE_PRO.to_owned())]),
            variation_ids: vec![
                TEST_VARIATION_ID.to_owned(),
                TEST_TRIGGER_VARIATION_ID.to_owned(),
            ],
            layer: Some(LayerMemberSpec {
                layer_id: TEST_LAYER_ID,
                layer_member_id: PINNED_MEMBER_ID,
            }),
        };
        let raw_json = Value::Dict(wire).to_json();
        let unpadded = encode_wire_json_payload(&raw_json);
        let padded = chromium_base::strings::base64url_encode(raw_json.as_bytes(), true);
        assert_ne!(padded, unpadded);
        assert!(padded.ends_with('='));
        assert_eq!(encode_for_testing(&expected), unpadded);
        assert_eq!(
            decode_experiment_overlay_payload(&unpadded),
            Some(expected.clone())
        );
        assert_eq!(decode_experiment_overlay_payload(&padded), Some(expected));
    }

    #[test]
    fn decodes_url_safe_alphabet_and_rejects_standard_base64() {
        let config = ExperimentOverlayConfig {
            source: ExperimentOverlayConfig::DEFAULT_SOURCE.to_owned(),
            study_name: TEST_STUDY_NAME.to_owned(),
            group_name: TEST_GROUP_NAME.to_owned(),
            params: BTreeMap::from([(PARAM_MODEL_TIER.to_owned(), ">>>???".to_owned())]),
            ..ExperimentOverlayConfig::default()
        };
        let encoded = encode_for_testing(&config);
        assert!(encoded.contains('-'));
        assert!(encoded.contains('_'));
        assert_eq!(decode_experiment_overlay_payload(&encoded), Some(config));

        let with_plus = encoded.replace('-', "+");
        assert_eq!(decode_experiment_overlay_payload(&with_plus), None);
        let with_slash = encoded.replace('_', "/");
        assert_eq!(decode_experiment_overlay_payload(&with_slash), None);
    }

    #[test]
    fn rejects_malformed_encoded_payloads() {
        assert_eq!(decode_experiment_overlay_payload(""), None);
        assert_eq!(decode_experiment_overlay_payload("A"), None);

        // Rejects spurious padding on an already-aligned payload.
        let aligned_unpadded = encode_wire_json_payload(r#"{"v":1,"s":"St","g":"G"}"#);
        assert_eq!(aligned_unpadded.len() % 4, 0);
        assert_eq!(
            decode_experiment_overlay_payload(&format!("{aligned_unpadded}=")),
            None
        );

        // Rejects percent-encoded padding (`%3D`) and tokens containing newlines.
        let valid_minimal_json = r#"{"v":1,"s":"S","g":"G"}"#;
        let unpadded_minimal = encode_wire_json_payload(valid_minimal_json);
        let padded_minimal =
            chromium_base::strings::base64url_encode(valid_minimal_json.as_bytes(), true);
        assert!(padded_minimal.ends_with('='));
        assert!(!padded_minimal.ends_with("=="));
        assert!(decode_experiment_overlay_payload(&padded_minimal).is_some());

        let percent_encoded_padding = format!("{}%3D", &padded_minimal[..padded_minimal.len() - 1]);
        assert_eq!(
            decode_experiment_overlay_payload(&percent_encoded_padding),
            None
        );

        let with_newline = format!("{}\n{}", &unpadded_minimal[..4], &unpadded_minimal[4..]);
        assert_eq!(decode_experiment_overlay_payload(&with_newline), None);

        assert_eq!(
            decode_experiment_overlay_payload("not-valid-base64!@#"),
            None
        );

        // Invalid UTF-8 inside a string value cannot be a JSON document here.
        let mut invalid_utf8_bytes = br#"{"v":1,"s":"S","g":"G","p":{"k":""#.to_vec();
        invalid_utf8_bytes.extend_from_slice(&[0xFF, 0xFE]);
        invalid_utf8_bytes.extend_from_slice(br#""}}"#);
        let invalid_utf8_token =
            chromium_base::strings::base64url_encode(&invalid_utf8_bytes, false);
        assert_eq!(decode_experiment_overlay_payload(&invalid_utf8_token), None);

        assert_eq!(
            decode_experiment_overlay_payload(&encode_wire_json_payload(
                r#"{"v":1,"s":"S","g":"G","p":{"k":"\uD800"}}"#
            )),
            None
        );
        assert_eq!(
            decode_experiment_overlay_payload(&encode_wire_json_payload("not json")),
            None
        );
        assert_eq!(
            decode_experiment_overlay_payload(&encode_wire_json_payload("[1]")),
            None
        );
        assert_eq!(
            decode_experiment_overlay_payload(&encode_wire_json_payload("{}")),
            None
        );
        assert_eq!(
            decode_experiment_overlay_payload(&encode_wire_json_payload(
                r#"{"v":2,"s":"S","g":"G"}"#
            )),
            None
        );
        assert_eq!(
            decode_experiment_overlay_payload(&encode_wire_json_payload(
                r#"{"v":1,"s":"S","g":"G","x":NaN}"#
            )),
            None
        );
        assert_eq!(
            decode_experiment_overlay_payload(&encode_wire_json_payload(
                r#"{"v":1,"s":"S","g":"G"}junk"#
            )),
            None
        );
    }

    #[test]
    fn enforces_encoded_payload_size_limit() {
        const _: () = assert!(ExperimentOverlayConfig::MAX_ENCODED_PAYLOAD_BYTES.is_multiple_of(4));
        let max_raw_json_bytes = (ExperimentOverlayConfig::MAX_ENCODED_PAYLOAD_BYTES / 4) * 3;

        let mut at_limit_config = ExperimentOverlayConfig {
            source: ExperimentOverlayConfig::DEFAULT_SOURCE.to_owned(),
            study_name: TEST_STUDY_NAME.to_owned(),
            group_name: TEST_GROUP_NAME.to_owned(),
            ..ExperimentOverlayConfig::default()
        };
        at_limit_config
            .params
            .insert(PARAM_MODEL_TIER.to_owned(), String::new());
        let base_json = Value::Dict(at_limit_config.to_dict()).to_json();
        assert!(base_json.len() < max_raw_json_bytes);
        at_limit_config.params.insert(
            PARAM_MODEL_TIER.to_owned(),
            "x".repeat(max_raw_json_bytes - base_json.len()),
        );
        let at_limit = encode_for_testing(&at_limit_config);
        assert_eq!(
            at_limit.len(),
            ExperimentOverlayConfig::MAX_ENCODED_PAYLOAD_BYTES
        );
        assert_eq!(
            decode_experiment_overlay_payload(&at_limit),
            Some(at_limit_config.clone())
        );

        let mut over_limit_config = at_limit_config.clone();
        over_limit_config
            .params
            .entry(PARAM_MODEL_TIER.to_owned())
            .or_default()
            .push('x');
        let over_limit = encode_for_testing(&over_limit_config);
        assert!(over_limit.len() > ExperimentOverlayConfig::MAX_ENCODED_PAYLOAD_BYTES);
        assert_eq!(decode_experiment_overlay_payload(&over_limit), None);
    }

    #[test]
    fn from_dict_and_to_dict_match_full_wire_payload() {
        let config = config_with_json(FULL_WIRE_PAYLOAD).expect("valid payload");
        assert_eq!(config.source, "finch_gcl");
        assert_eq!(config.study_name, "AIFuseboxIOSModelPicker");
        assert_eq!(config.group_name, "Enabled_Arm2");
        assert_eq!(config.enable_features, vec!["FeatureA".to_owned()]);
        assert_eq!(config.disable_features, vec!["FeatureB".to_owned()]);
        assert_eq!(
            config.params,
            BTreeMap::from([(PARAM_MAX_ITEMS.to_owned(), "4".to_owned())])
        );
        assert_eq!(
            config.variation_ids,
            vec!["3391024".to_owned(), "t3391025".to_owned()]
        );
        assert_eq!(
            config.layer,
            Some(LayerMemberSpec {
                layer_id: 42,
                layer_member_id: 1
            })
        );
        assert_eq!(config.to_dict(), parse_dict(FULL_WIRE_PAYLOAD));
    }

    #[test]
    fn from_dict_and_to_dict_match_minimal_wire_payload() {
        let config =
            config_with_json(r#"{"v": 1, "s": "Study", "g": "Group"}"#).expect("valid payload");
        assert_eq!(config.source, ExperimentOverlayConfig::DEFAULT_SOURCE);
        assert_eq!(
            config.to_dict(),
            parse_dict(r#"{"v": 1, "src": "json", "s": "Study", "g": "Group"}"#)
        );
    }

    #[test]
    fn get_all_referenced_features_returns_union() {
        let mut config = ExperimentOverlayConfig::default();
        assert!(config.get_all_referenced_features().is_empty());
        config.enable_features = vec!["FeatureB".to_owned(), "FeatureA".to_owned()];
        config.disable_features = vec!["FeatureC".to_owned()];
        assert_eq!(
            config
                .get_all_referenced_features()
                .into_iter()
                .collect::<Vec<_>>(),
            vec!["FeatureA", "FeatureB", "FeatureC"]
        );
    }

    #[test]
    fn from_dict_rejects_missing_version() {
        let mut dict = create_minimal_payload_dict();
        dict.remove("v");
        assert_eq!(ExperimentOverlayConfig::from_dict(&dict), None);
    }

    #[test]
    fn from_dict_rejects_unsupported_version() {
        let mut dict = create_minimal_payload_dict();
        dict.insert("v".to_owned(), Value::Int(2));
        assert_eq!(ExperimentOverlayConfig::from_dict(&dict), None);
    }

    #[test]
    fn from_dict_rejects_wrong_type() {
        for key in ["src", "ef", "df", "p", "vid", "l"] {
            let mut dict = create_minimal_payload_dict();
            dict.insert(key.to_owned(), Value::Int(123));
            assert_eq!(ExperimentOverlayConfig::from_dict(&dict), None, "key {key}");
        }
    }

    #[test]
    fn from_dict_validates_name() {
        let cases: [(&str, &str, &str, bool); 17] = [
            ("StudyEmpty", "s", "", false),
            ("StudySlash", "s", "Study/Name", false),
            ("StudyComma", "s", "Study,Name", false),
            ("StudyLessThan", "s", "Study<Name", false),
            ("StudyAsterisk", "s", "Study*Name", false),
            ("StudyControl", "s", "Study\x01Name", false),
            ("StudyTab", "s", "Study\tName", false),
            ("StudyDel", "s", "Study\x7FName", false),
            ("StudyUtf8", "s", "Study\u{e9}Name", false),
            ("StudyPeriodAndColon", "s", "Study.Name:V2", true),
            ("GroupEmpty", "g", "", false),
            ("GroupSlash", "g", "Group/Name", false),
            ("GroupLessThan", "g", "Group<Name", false),
            ("GroupAsterisk", "g", "Group*Name", false),
            ("GroupControl", "g", "Group\x01Name", false),
            ("GroupTab", "g", "Group\tName", false),
            ("GroupDel", "g", "Group\x7FName", false),
        ];
        for (test_name, key, name, accepted) in cases {
            let mut dict = create_minimal_payload_dict();
            dict.insert(key.to_owned(), Value::from(name));
            assert_eq!(
                ExperimentOverlayConfig::from_dict(&dict).is_some(),
                accepted,
                "{test_name}"
            );
        }
        let mut dict = create_minimal_payload_dict();
        dict.insert("g".to_owned(), Value::from("Group\u{e9}Name"));
        assert_eq!(ExperimentOverlayConfig::from_dict(&dict), None, "GroupUtf8");
        let mut dict = create_minimal_payload_dict();
        dict.insert(
            "g".to_owned(),
            Value::from("Enabled,max_queue_time:75ms,_V4.1"),
        );
        assert!(
            ExperimentOverlayConfig::from_dict(&dict).is_some(),
            "GroupListSeparators"
        );
    }

    #[test]
    fn from_dict_validates_feature_name() {
        let cases: [(&str, &str, bool); 12] = [
            ("Empty", "", false),
            ("Slash", "Feature/X", false),
            ("Comma", "Feature,X", false),
            ("LessThan", "Feature<X", false),
            ("Asterisk", "Feature*X", false),
            ("Control", "Feature\x01X", false),
            ("Tab", "Feature\tX", false),
            ("Del", "Feature\x7FX", false),
            ("Utf8", "Feature\u{e9}X", false),
            ("OptInFlag", "EnableExperimentOverlay", false),
            ("KillSwitch", "ExperimentOverlayKillSwitch", false),
            ("PeriodAndColon", "Feature.Name:V2", true),
        ];
        for (test_name, name, accepted) in cases {
            for list_key in ["ef", "df"] {
                let mut dict = create_minimal_payload_dict();
                dict.insert(list_key.to_owned(), string_list_value(&[name]));
                assert_eq!(
                    ExperimentOverlayConfig::from_dict(&dict).is_some(),
                    accepted,
                    "{test_name} in {list_key}"
                );
            }
        }
    }

    #[test]
    fn from_dict_rejects_duplicate_feature() {
        for list_key in ["ef", "df"] {
            let mut dict = create_minimal_payload_dict();
            dict.insert(
                list_key.to_owned(),
                string_list_value(&[TEST_FEATURE_NAME, CONFLICT_FEATURE_NAME, TEST_FEATURE_NAME]),
            );
            assert_eq!(
                ExperimentOverlayConfig::from_dict(&dict),
                None,
                "{list_key}"
            );
        }
    }

    #[test]
    fn from_dict_rejects_feature_in_both_lists() {
        let mut dict = create_minimal_payload_dict();
        dict.insert("ef".to_owned(), string_list_value(&[CONFLICT_FEATURE_NAME]));
        dict.insert("df".to_owned(), string_list_value(&[CONFLICT_FEATURE_NAME]));
        assert_eq!(ExperimentOverlayConfig::from_dict(&dict), None);
    }

    #[test]
    fn from_dict_rejects_empty_param_key() {
        let mut dict = create_minimal_payload_dict();
        dict.insert(
            "p".to_owned(),
            Value::Dict(Dict::from([(String::new(), Value::from(PARAM_VALUE_PRO))])),
        );
        assert_eq!(ExperimentOverlayConfig::from_dict(&dict), None);
    }

    #[test]
    fn from_dict_rejects_invalid_variation_ids() {
        let cases: [&[&str]; 9] = [
            &["abc"],
            &["0"],
            &["-42"],
            &["t"],
            &["t0"],
            &["+3391024"],
            &["t+3391024"],
            &["3391024", "3391024"],
            &["3391024", "t3391024"],
        ];
        for ids in cases {
            let mut dict = create_minimal_payload_dict();
            dict.insert("vid".to_owned(), string_list_value(ids));
            assert_eq!(ExperimentOverlayConfig::from_dict(&dict), None, "{ids:?}");
        }
    }

    #[test]
    fn from_dict_rejects_invalid_layer() {
        for (layer_id, member_id) in [(0, 1), (1, 0), (-1, 1), (1, -1)] {
            let mut dict = create_minimal_payload_dict();
            dict.insert(
                "l".to_owned(),
                Value::Dict(Dict::from([
                    ("id".to_owned(), Value::Int(layer_id)),
                    ("m".to_owned(), Value::Int(member_id)),
                ])),
            );
            assert_eq!(
                ExperimentOverlayConfig::from_dict(&dict),
                None,
                "({layer_id}, {member_id})"
            );
        }
    }

    #[test]
    fn conflict_types_round_trip() {
        for conflict_type in [
            ConflictType::ChromeFlags,
            ConflictType::SeedSameStudy,
            ConflictType::SeedFeatureOverlap,
            ConflictType::SeedLayerConflict,
        ] {
            let type_string = ExperimentOverlayConflict::type_to_string(conflict_type);
            assert_eq!(
                ExperimentOverlayConflict::type_from_string(type_string),
                Some(conflict_type)
            );
            let conflict = ExperimentOverlayConflict::new(
                conflict_type,
                CONFLICT_FEATURE_NAME,
                ExperimentOverlayConflict::STATE_ENABLED,
            );
            assert_eq!(
                ExperimentOverlayConflict::from_dict(&conflict.to_dict()),
                Some(conflict)
            );
        }
        assert_eq!(
            ExperimentOverlayConflict::type_from_string("unknown_type"),
            None
        );
    }

    #[test]
    fn conflict_dict_serialization_matches_literal_json() {
        let with_detail = ExperimentOverlayConflict::new(
            ConflictType::ChromeFlags,
            CONFLICTING_FLAG_NAME,
            ExperimentOverlayConflict::STATE_ENABLED,
        );
        let with_detail_json = r#"{
    "type": "chrome_flags",
    "name": "some-flag-name",
    "detail": "Enabled"
  }"#;
        assert_eq!(with_detail.to_dict(), parse_dict(with_detail_json));
        assert_eq!(
            ExperimentOverlayConflict::from_dict(&parse_dict(with_detail_json)),
            Some(with_detail)
        );

        let without_detail = ExperimentOverlayConflict::new(
            ConflictType::SeedSameStudy,
            COMPETING_FEATURE_STUDY_NAME,
            "",
        );
        let without_detail_json = r#"{
    "type": "seed_same_study",
    "name": "CompetingOmniboxStudy"
  }"#;
        assert_eq!(without_detail.to_dict(), parse_dict(without_detail_json));
        assert_eq!(
            ExperimentOverlayConflict::from_dict(&parse_dict(without_detail_json)),
            Some(without_detail.clone())
        );
        assert_eq!(
            ExperimentOverlayConflict::from_dict(&parse_dict(
                r#"{
                    "type": "seed_same_study",
                    "name": "CompetingOmniboxStudy",
                    "detail": ""
                  }"#
            )),
            Some(without_detail)
        );
    }

    #[test]
    fn conflict_from_dict_returns_none_for_invalid_dicts() {
        let cases = [
            r#"{"name": "Flag"}"#,
            r#"{"type": 123, "name": "Flag"}"#,
            r#"{"type": "unknown_type", "name": "Flag"}"#,
            r#"{"type": "chrome_flags"}"#,
            r#"{"type": "chrome_flags", "name": ""}"#,
            r#"{"type": "chrome_flags", "name": 42}"#,
            r#"{"type": "chrome_flags", "name": "Flag", "detail": null}"#,
            r#"{"type": "chrome_flags", "name": "Flag", "detail": 123}"#,
            r#"{"type": "chrome_flags", "name": "Flag", "detail": []}"#,
        ];
        for json in cases {
            assert_eq!(
                ExperimentOverlayConflict::from_dict(&parse_dict(json)),
                None,
                "{json}"
            );
        }
    }

    #[test]
    fn parse_variation_id_accepts_digits() {
        assert_eq!(
            parse_experiment_overlay_variation_id("3391024"),
            Some(3391024)
        );
        assert_eq!(
            parse_experiment_overlay_variation_id("t3391024"),
            Some(3391024)
        );
    }

    #[test]
    fn parse_variation_id_rejects_invalid_input() {
        for raw in [
            "",
            "t",
            "0",
            "t0",
            "-5",
            "+5",
            "t+5",
            " 5",
            "5 ",
            "5a",
            "tt5",
            "99999999999",
        ] {
            assert_eq!(parse_experiment_overlay_variation_id(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn channel_gating() {
        assert!(is_experiment_overlay_allowed(Channel::Unknown));
        assert!(is_experiment_overlay_allowed(Channel::Canary));
        assert!(is_experiment_overlay_allowed(Channel::Dev));
        assert!(!is_experiment_overlay_allowed(Channel::Beta));
        assert!(!is_experiment_overlay_allowed(Channel::Stable));
    }

    #[test]
    fn feature_gating() {
        assert!(!is_experiment_overlay_feature_enabled(None));
        assert!(!is_experiment_overlay_feature_enabled(Some(
            &FeatureList::default()
        )));

        let mut opted_in = FeatureList::default();
        opted_in.set_enabled(&ENABLE_EXPERIMENT_OVERLAY, true);
        assert!(is_experiment_overlay_feature_enabled(Some(&opted_in)));

        opted_in.set_enabled(&EXPERIMENT_OVERLAY_KILL_SWITCH, true);
        assert!(!is_experiment_overlay_feature_enabled(Some(&opted_in)));
    }

    // The seeds of the three FUZZ_TEST cases. The random input generation of
    // fuzztest is not ported, only the seed inputs and their checks.

    #[test]
    fn fuzz_seeds_decode_payload_does_not_crash() {
        let seeds = [
            encode_wire_json_payload(FULL_WIRE_PAYLOAD),
            chromium_base::strings::base64url_encode(FULL_WIRE_PAYLOAD.as_bytes(), true),
            encode_wire_json_payload(r#"{"v":1,"s":"S","g":"G"}"#),
        ];
        for seed in seeds {
            if let Some(config) = decode_experiment_overlay_payload(&seed) {
                verify_valid_overlay_config_invariants(&config);
            }
        }
    }

    #[test]
    fn fuzz_seeds_from_dict_does_not_crash() {
        let seeds = [create_minimal_payload_dict(), parse_dict(FULL_WIRE_PAYLOAD)];
        for dict in seeds {
            if let Some(config) = ExperimentOverlayConfig::from_dict(&dict) {
                verify_valid_overlay_config_invariants(&config);
            }
        }
    }

    #[test]
    fn fuzz_seeds_conflict_from_dict_does_not_crash() {
        let seeds = [
            ExperimentOverlayConflict::new(
                ConflictType::ChromeFlags,
                CONFLICTING_FLAG_NAME,
                ExperimentOverlayConflict::STATE_ENABLED,
            )
            .to_dict(),
            ExperimentOverlayConflict::new(
                ConflictType::SeedSameStudy,
                COMPETING_FEATURE_STUDY_NAME,
                "",
            )
            .to_dict(),
        ];
        for dict in seeds {
            if let Some(conflict) = ExperimentOverlayConflict::from_dict(&dict) {
                assert!(!conflict.conflicting_name.is_empty());
                assert_eq!(
                    ExperimentOverlayConflict::from_dict(&conflict.to_dict()),
                    Some(conflict)
                );
            }
        }
    }

    fn verify_valid_overlay_config_invariants(config: &ExperimentOverlayConfig) {
        assert_eq!(
            ExperimentOverlayConfig::from_dict(&config.to_dict()),
            Some(config.clone())
        );
        assert_eq!(
            config.get_all_referenced_features().len(),
            config.enable_features.len() + config.disable_features.len()
        );
    }
}
