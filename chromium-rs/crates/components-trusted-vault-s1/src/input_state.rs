// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/common/input_state.h` and `.cc`.
//!
//! `EstimateMemoryUsage` is not ported. It needs
//! `base::trace_event::EstimateMemoryUsage`, whose values depend on the
//! capacities and sizes of C++ containers.

use std::collections::BTreeMap;

use chromium_proto::third_party::omnibox_proto::input_type::InputType;
use chromium_proto::third_party::omnibox_proto::input_type_config::InputTypeConfig;
use chromium_proto::third_party::omnibox_proto::model_config::ModelConfig;
use chromium_proto::third_party::omnibox_proto::model_mode::ModelMode;
use chromium_proto::third_party::omnibox_proto::searchbox_config::SearchboxConfig;
use chromium_proto::third_party::omnibox_proto::section_config::SectionConfig;
use chromium_proto::third_party::omnibox_proto::tool_config::ToolConfig;
use chromium_proto::third_party::omnibox_proto::tool_mode::ToolMode;

/// `kDefaultMaxTotalInputs`.
pub const DEFAULT_MAX_TOTAL_INPUTS: i32 = 10;

/// `ToolKey`.
pub type ToolKey = i32;
/// `ModelKey`.
pub type ModelKey = i32;

/// `kUnspecifiedToolKey`.
pub const UNSPECIFIED_TOOL_KEY: ToolKey = ToolMode::TOOL_MODE_UNSPECIFIED.0;
/// `kUnspecifiedModelKey`.
pub const UNSPECIFIED_MODEL_KEY: ModelKey = ModelMode::MODEL_MODE_UNSPECIFIED.0;

/// `InputState`: the tools, models and input types that the searchbox allows,
/// and their configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct InputState {
    pub allowed_tools: Vec<ToolKey>,
    pub allowed_models: Vec<ModelKey>,
    pub allowed_input_types: Vec<InputType>,
    pub active_tool: ToolKey,
    pub active_model: ModelKey,
    pub disabled_tools: Vec<ToolKey>,
    pub disabled_models: Vec<ModelKey>,
    pub disabled_input_types: Vec<InputType>,
    pub tool_configs: Vec<ToolConfig>,
    pub model_configs: Vec<ModelConfig>,
    pub input_type_configs: Vec<InputTypeConfig>,
    pub tools_section_config: Option<SectionConfig>,
    pub model_section_config: Option<SectionConfig>,
    pub max_inputs_by_type: BTreeMap<InputType, i32>,
    pub max_total_inputs: i32,
    pub hint_text: String,
    pub image_gen_upload_active: bool,
    pub will_fulfill_in_aim: bool,
}

impl Default for InputState {
    /// The C++ default constructor, with its default member values.
    fn default() -> Self {
        Self {
            allowed_tools: Vec::new(),
            allowed_models: Vec::new(),
            allowed_input_types: Vec::new(),
            active_tool: UNSPECIFIED_TOOL_KEY,
            active_model: UNSPECIFIED_MODEL_KEY,
            disabled_tools: Vec::new(),
            disabled_models: Vec::new(),
            disabled_input_types: Vec::new(),
            tool_configs: Vec::new(),
            model_configs: Vec::new(),
            input_type_configs: Vec::new(),
            tools_section_config: None,
            model_section_config: None,
            max_inputs_by_type: BTreeMap::new(),
            max_total_inputs: 0,
            hint_text: String::new(),
            image_gen_upload_active: false,
            will_fulfill_in_aim: true,
        }
    }
}

impl InputState {
    /// `GetDefaultModel`: the first allowed model, or the unspecified model.
    pub fn get_default_model(&self) -> ModelKey {
        self.allowed_models
            .first()
            .copied()
            .unwrap_or(UNSPECIFIED_MODEL_KEY)
    }
}

/// `FillMissingKeys`: sets the keys that the config leaves out, from the enum
/// values of the same tool or model, and copies the allowed tools of a model
/// rule into its allowed tool keys.
pub fn fill_missing_keys(config: &mut SearchboxConfig) {
    for tool_config in &mut config.tool_configs {
        if tool_config.tool_key() == UNSPECIFIED_TOOL_KEY {
            tool_config.tool_key = Some(tool_config.tool().0);
        }
    }
    for model_config in &mut config.model_configs {
        if model_config.model_key() == UNSPECIFIED_MODEL_KEY {
            model_config.model_key = Some(model_config.model().0);
        }
        let rule_has_no_tool_keys = model_config
            .rule
            .as_ref()
            .is_none_or(|rule| rule.allowed_tool_keys.is_empty());
        if rule_has_no_tool_keys {
            let allowed_tools: Vec<ToolMode> = model_config
                .rule
                .as_ref()
                .map(|rule| rule.allowed_tools.clone())
                .unwrap_or_default();
            for tool in allowed_tools {
                model_config
                    .rule
                    .get_or_insert_with(Default::default)
                    .allowed_tool_keys
                    .push(tool.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_proto::third_party::omnibox_proto::model_rule::ModelRule;
    use chromium_proto::third_party::omnibox_proto::tool_config::ToolConfig;

    use super::*;

    #[test]
    fn fill_missing_keys_copies_deprecated_enums() {
        let mut config = SearchboxConfig {
            tool_configs: vec![ToolConfig {
                tool: Some(ToolMode::TOOL_MODE_DEEP_SEARCH),
                ..Default::default()
            }],
            model_configs: vec![
                ModelConfig {
                    model: Some(ModelMode::MODEL_MODE_GEMINI_PRO),
                    rule: Some(ModelRule {
                        allowed_tools: vec![
                            ToolMode::TOOL_MODE_IMAGE_GEN,
                            ToolMode::TOOL_MODE_CANVAS,
                        ],
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                ModelConfig {
                    model: Some(ModelMode::MODEL_MODE_GEMINI_REGULAR),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        fill_missing_keys(&mut config);
        assert_eq!(
            config.tool_configs[0].tool_key(),
            ToolMode::TOOL_MODE_DEEP_SEARCH.0
        );
        assert_eq!(
            config.model_configs[0].model_key(),
            ModelMode::MODEL_MODE_GEMINI_PRO.0
        );
        let rule = config.model_configs[0].rule.clone().unwrap_or_default();
        assert_eq!(
            rule.allowed_tool_keys,
            vec![
                ToolMode::TOOL_MODE_IMAGE_GEN.0,
                ToolMode::TOOL_MODE_CANVAS.0
            ]
        );
        assert_eq!(
            config.model_configs[1].model_key(),
            ModelMode::MODEL_MODE_GEMINI_REGULAR.0
        );
        assert!(config.model_configs[1].rule.is_none());
    }

    #[test]
    fn fill_missing_keys_keeps_keys() {
        let mut config = SearchboxConfig {
            tool_configs: vec![ToolConfig {
                tool_key: Some(999),
                ..Default::default()
            }],
            model_configs: vec![ModelConfig {
                model_key: Some(998),
                rule: Some(ModelRule {
                    allowed_tool_keys: vec![999],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        fill_missing_keys(&mut config);
        assert_eq!(config.tool_configs[0].tool_key(), 999);
        assert_eq!(config.model_configs[0].model_key(), 998);
        let rule = config.model_configs[0].rule.clone().unwrap_or_default();
        assert_eq!(rule.allowed_tool_keys, vec![999]);
    }

    #[test]
    fn default_model_is_first_allowed_model() {
        let mut state = InputState::default();
        assert_eq!(state.get_default_model(), UNSPECIFIED_MODEL_KEY);
        state.allowed_models = vec![7, 8];
        assert_eq!(state.get_default_model(), 7);
    }
}
