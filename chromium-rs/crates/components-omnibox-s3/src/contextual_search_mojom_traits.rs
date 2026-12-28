// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/omnibox/composebox/contextual_search_mojom_traits.{h,cc}.
//!
//! Each `EnumTraits` and `StructTraits` specialization of the C++ file is a
//! struct here with the same name, and its functions have the names of the C++
//! static members. `to_mojom` is the C++ serialization, built from the getters.
//! `from_mojom` is the C++ `Read`: it returns `None` where the C++ returns
//! false.
//!
//! The generated mojom types are plain structs and enums in Rust, not data
//! views. The reads that cannot fail in C++ therefore cannot fail here either.
//! An enum value that the wire does not list cannot be built as a mojom value,
//! so the fallback arms that C++ runs for such values are not reachable.

use std::collections::BTreeMap;

use chromium_mojom::components::omnibox::composebox::composebox_query as mojom;
use chromium_proto::third_party::omnibox_proto::icon::Icon;
use chromium_proto::third_party::omnibox_proto::icon_resource_ids::IconResourceIds;
use chromium_proto::third_party::omnibox_proto::input_type::InputType;
use chromium_proto::third_party::omnibox_proto::input_type_config::InputTypeConfig;
use chromium_proto::third_party::omnibox_proto::model_config::ModelConfig;
use chromium_proto::third_party::omnibox_proto::section_config::SectionConfig;
use chromium_proto::third_party::omnibox_proto::tool_config::ToolConfig;
use chromium_proto::third_party::omnibox_proto::url_param::UrlParam;
use chromium_proto::wire::EnumType;
use components_affiliations_s1::contextual_search_types::{
    ContextUploadErrorType, ContextUploadStatus,
};
use components_trusted_vault_s1::input_state::{InputState, ModelKey, ToolKey};

/// `IconResourceIds` value that the traits never send: C++ `PLACE_WHITE`.
const PLACE_WHITE: i32 = IconResourceIds::PLACE_WHITE.0;

/// `EnumTraits<composebox_query::mojom::InputType, omnibox::InputType>`.
pub struct InputTypeEnumTraits;

impl InputTypeEnumTraits {
    /// `EnumTraits::ToMojom`. A number that the proto does not list becomes
    /// `kUnspecified`, as in C++.
    pub fn to_mojom(input: InputType) -> mojom::InputType {
        if !input.is_valid() {
            return mojom::InputType::kUnspecified;
        }
        match input {
            InputType::INPUT_TYPE_UNSPECIFIED => mojom::InputType::kUnspecified,
            InputType::INPUT_TYPE_LENS_IMAGE => mojom::InputType::kLensImage,
            InputType::INPUT_TYPE_LENS_FILE => mojom::InputType::kLensFile,
            InputType::INPUT_TYPE_BROWSER_TAB => mojom::InputType::kBrowserTab,
            InputType::INPUT_TYPE_DRIVE => mojom::InputType::kDrive,
            _ => mojom::InputType::kUnspecified,
        }
    }

    /// `EnumTraits::FromMojom`.
    pub fn from_mojom(input: mojom::InputType) -> InputType {
        match input {
            mojom::InputType::kUnspecified => InputType::INPUT_TYPE_UNSPECIFIED,
            mojom::InputType::kLensImage => InputType::INPUT_TYPE_LENS_IMAGE,
            mojom::InputType::kLensFile => InputType::INPUT_TYPE_LENS_FILE,
            mojom::InputType::kBrowserTab => InputType::INPUT_TYPE_BROWSER_TAB,
            mojom::InputType::kDrive => InputType::INPUT_TYPE_DRIVE,
        }
    }
}

/// `EnumTraits<composebox_query::mojom::ContextUploadStatus,
/// contextual_search::ContextUploadStatus>`.
pub struct ContextUploadStatusTraits;

impl ContextUploadStatusTraits {
    /// `EnumTraits::ToMojom`.
    pub fn to_mojom(input: ContextUploadStatus) -> mojom::ContextUploadStatus {
        match input {
            ContextUploadStatus::NotUploaded => mojom::ContextUploadStatus::kNotUploaded,
            ContextUploadStatus::Processing => mojom::ContextUploadStatus::kProcessing,
            ContextUploadStatus::ValidationFailed => mojom::ContextUploadStatus::kValidationFailed,
            ContextUploadStatus::UploadStarted => mojom::ContextUploadStatus::kUploadStarted,
            ContextUploadStatus::UploadSuccessful => mojom::ContextUploadStatus::kUploadSuccessful,
            ContextUploadStatus::UploadFailed => mojom::ContextUploadStatus::kUploadFailed,
            ContextUploadStatus::UploadExpired => mojom::ContextUploadStatus::kUploadExpired,
            ContextUploadStatus::ProcessingSuggestSignalsReady => {
                mojom::ContextUploadStatus::kProcessingSuggestSignalsReady
            }
            ContextUploadStatus::UploadReplaced => mojom::ContextUploadStatus::kUploadReplaced,
        }
    }

    /// `EnumTraits::FromMojom`.
    pub fn from_mojom(input: mojom::ContextUploadStatus) -> ContextUploadStatus {
        match input {
            mojom::ContextUploadStatus::kNotUploaded => ContextUploadStatus::NotUploaded,
            mojom::ContextUploadStatus::kProcessing => ContextUploadStatus::Processing,
            mojom::ContextUploadStatus::kValidationFailed => ContextUploadStatus::ValidationFailed,
            mojom::ContextUploadStatus::kUploadStarted => ContextUploadStatus::UploadStarted,
            mojom::ContextUploadStatus::kUploadSuccessful => ContextUploadStatus::UploadSuccessful,
            mojom::ContextUploadStatus::kUploadFailed => ContextUploadStatus::UploadFailed,
            mojom::ContextUploadStatus::kUploadExpired => ContextUploadStatus::UploadExpired,
            mojom::ContextUploadStatus::kProcessingSuggestSignalsReady => {
                ContextUploadStatus::ProcessingSuggestSignalsReady
            }
            mojom::ContextUploadStatus::kUploadReplaced => ContextUploadStatus::UploadReplaced,
        }
    }
}

/// `EnumTraits<composebox_query::mojom::ContextUploadErrorType,
/// contextual_search::ContextUploadErrorType>`.
pub struct ContextUploadErrorTypeTraits;

impl ContextUploadErrorTypeTraits {
    /// `EnumTraits::ToMojom`.
    pub fn to_mojom(input: ContextUploadErrorType) -> mojom::ContextUploadErrorType {
        match input {
            ContextUploadErrorType::Unknown => mojom::ContextUploadErrorType::kUnknown,
            ContextUploadErrorType::BrowserProcessingError => {
                mojom::ContextUploadErrorType::kBrowserProcessingError
            }
            ContextUploadErrorType::NetworkError => mojom::ContextUploadErrorType::kNetworkError,
            ContextUploadErrorType::ServerError => mojom::ContextUploadErrorType::kServerError,
            ContextUploadErrorType::ServerSizeLimitExceeded => {
                mojom::ContextUploadErrorType::kServerSizeLimitExceeded
            }
            ContextUploadErrorType::Aborted => mojom::ContextUploadErrorType::kAborted,
            ContextUploadErrorType::ImageProcessingError => {
                mojom::ContextUploadErrorType::kImageProcessingError
            }
            ContextUploadErrorType::BrowserProcessingFileTooLargeError => {
                mojom::ContextUploadErrorType::kBrowserProcessingFileTooLargeError
            }
            ContextUploadErrorType::BrowserProcessingFileEmptyError => {
                mojom::ContextUploadErrorType::kBrowserProcessingFileEmptyError
            }
            ContextUploadErrorType::BrowserProcessingMaxFilesExceededError => {
                mojom::ContextUploadErrorType::kBrowserProcessingMaxFilesExceededError
            }
            ContextUploadErrorType::BrowserProcessingUnsupportedFileTypeError => {
                mojom::ContextUploadErrorType::kBrowserProcessingUnsupportedFileTypeError
            }
            ContextUploadErrorType::BrowserProcessingFileUploadNotAllowedError => {
                mojom::ContextUploadErrorType::kBrowserProcessingFileUploadNotAllowedError
            }
            ContextUploadErrorType::BrowserProcessingMaxImagesExceededError => {
                mojom::ContextUploadErrorType::kBrowserProcessingMaxImagesExceededError
            }
            ContextUploadErrorType::BrowserProcessingMaxPdfsExceededError => {
                mojom::ContextUploadErrorType::kBrowserProcessingMaxPdfsExceededError
            }
        }
    }

    /// `EnumTraits::FromMojom`.
    pub fn from_mojom(input: mojom::ContextUploadErrorType) -> ContextUploadErrorType {
        match input {
            mojom::ContextUploadErrorType::kUnknown => ContextUploadErrorType::Unknown,
            mojom::ContextUploadErrorType::kBrowserProcessingError => {
                ContextUploadErrorType::BrowserProcessingError
            }
            mojom::ContextUploadErrorType::kNetworkError => ContextUploadErrorType::NetworkError,
            mojom::ContextUploadErrorType::kServerError => ContextUploadErrorType::ServerError,
            mojom::ContextUploadErrorType::kServerSizeLimitExceeded => {
                ContextUploadErrorType::ServerSizeLimitExceeded
            }
            mojom::ContextUploadErrorType::kAborted => ContextUploadErrorType::Aborted,
            mojom::ContextUploadErrorType::kImageProcessingError => {
                ContextUploadErrorType::ImageProcessingError
            }
            mojom::ContextUploadErrorType::kBrowserProcessingFileTooLargeError => {
                ContextUploadErrorType::BrowserProcessingFileTooLargeError
            }
            mojom::ContextUploadErrorType::kBrowserProcessingFileEmptyError => {
                ContextUploadErrorType::BrowserProcessingFileEmptyError
            }
            mojom::ContextUploadErrorType::kBrowserProcessingMaxFilesExceededError => {
                ContextUploadErrorType::BrowserProcessingMaxFilesExceededError
            }
            mojom::ContextUploadErrorType::kBrowserProcessingUnsupportedFileTypeError => {
                ContextUploadErrorType::BrowserProcessingUnsupportedFileTypeError
            }
            mojom::ContextUploadErrorType::kBrowserProcessingFileUploadNotAllowedError => {
                ContextUploadErrorType::BrowserProcessingFileUploadNotAllowedError
            }
            mojom::ContextUploadErrorType::kBrowserProcessingMaxImagesExceededError => {
                ContextUploadErrorType::BrowserProcessingMaxImagesExceededError
            }
            mojom::ContextUploadErrorType::kBrowserProcessingMaxPdfsExceededError => {
                ContextUploadErrorType::BrowserProcessingMaxPdfsExceededError
            }
        }
    }
}

/// `AreNonNegative`: whether every key is zero or more.
fn are_non_negative(keys: &[i32]) -> bool {
    keys.iter().all(|&key| key >= 0)
}

/// `StructTraits<composebox_query::mojom::AimUrlParamDataView, omnibox::UrlParam>`.
pub struct AimUrlParamTraits;

impl AimUrlParamTraits {
    /// `StructTraits::param_key`.
    pub fn param_key(param: &UrlParam) -> &str {
        param.param_key()
    }

    /// `StructTraits::param_value`.
    pub fn param_value(param: &UrlParam) -> &str {
        param.param_value()
    }

    /// The mojom form, built from `param_key` and `param_value`.
    pub fn to_mojom(param: &UrlParam) -> mojom::AimUrlParam {
        mojom::AimUrlParam {
            param_key: Self::param_key(param).to_owned(),
            param_value: Self::param_value(param).to_owned(),
        }
    }

    /// `StructTraits::Read`. Reading a string cannot fail here.
    pub fn read(data: mojom::AimUrlParam) -> Option<UrlParam> {
        Some(UrlParam {
            param_key: Some(data.param_key),
            param_value: Some(data.param_value),
            ..Default::default()
        })
    }
}

/// `StructTraits<composebox_query::mojom::ToolConfigDataView, omnibox::ToolConfig>`.
pub struct ToolConfigTraits;

impl ToolConfigTraits {
    /// `StructTraits::tool`: the tool key, which the mojom calls `tool`.
    pub fn tool(config: &ToolConfig) -> ToolKey {
        config.tool_key()
    }

    /// `StructTraits::disable_active_model_selection`.
    pub fn disable_active_model_selection(config: &ToolConfig) -> bool {
        config.disable_active_model_selection()
    }

    /// `StructTraits::menu_label`.
    pub fn menu_label(config: &ToolConfig) -> &str {
        config.menu_label()
    }

    /// `StructTraits::chip_label`.
    pub fn chip_label(config: &ToolConfig) -> &str {
        config.chip_label()
    }

    /// `StructTraits::hint_text`.
    pub fn hint_text(config: &ToolConfig) -> &str {
        config.hint_text()
    }

    /// `StructTraits::aim_url_params`: a copy of the parameters.
    pub fn aim_url_params(config: &ToolConfig) -> Vec<UrlParam> {
        config.aim_url_params.clone()
    }

    /// `StructTraits::menu_tooltip`.
    pub fn menu_tooltip(config: &ToolConfig) -> &str {
        config.menu_tooltip()
    }

    /// `StructTraits::chip_a11y_label`.
    pub fn chip_a11y_label(config: &ToolConfig) -> &str {
        config.chip_a11y_label()
    }

    /// `StructTraits::icon`: the icon number if the config has a valid icon
    /// and it is not `PLACE_WHITE`, else `PLACE_WHITE`.
    pub fn icon(config: &ToolConfig) -> i32 {
        icon_number(config.icon.as_ref())
    }

    /// The mojom form, built from the getters above.
    pub fn to_mojom(config: &ToolConfig) -> mojom::ToolConfig {
        mojom::ToolConfig {
            tool: Self::tool(config),
            disable_active_model_selection: Self::disable_active_model_selection(config),
            menu_label: Self::menu_label(config).to_owned(),
            chip_label: Self::chip_label(config).to_owned(),
            hint_text: Self::hint_text(config).to_owned(),
            aim_url_params: Self::aim_url_params(config)
                .iter()
                .map(AimUrlParamTraits::to_mojom)
                .collect(),
            menu_tooltip: Self::menu_tooltip(config).to_owned(),
            chip_a11y_label: Self::chip_a11y_label(config).to_owned(),
            icon: Self::icon(config),
        }
    }

    /// `StructTraits::Read`. `None` if the tool key is not positive, or a
    /// parameter does not read.
    pub fn read(data: mojom::ToolConfig) -> Option<ToolConfig> {
        if data.tool <= 0 {
            return None;
        }
        let aim_url_params = data
            .aim_url_params
            .into_iter()
            .map(AimUrlParamTraits::read)
            .collect::<Option<Vec<_>>>()?;
        let mut output = ToolConfig {
            tool_key: Some(data.tool),
            disable_active_model_selection: Some(data.disable_active_model_selection),
            menu_label: Some(data.menu_label),
            chip_label: Some(data.chip_label),
            hint_text: Some(data.hint_text),
            aim_url_params,
            menu_tooltip: Some(data.menu_tooltip),
            chip_a11y_label: Some(data.chip_a11y_label),
            ..Default::default()
        };
        output.icon = read_icon(data.icon);
        Some(output)
    }
}

/// `ModelConfig`'s icon getter, shared by the tool and the model.
fn icon_number(icon: Option<&Icon>) -> i32 {
    if let Some(icon_id) = icon.and_then(|icon| icon.icon_id) {
        if icon_id.is_valid() {
            return icon_id.0;
        }
    }
    PLACE_WHITE
}

/// The icon of `Read`: set only if the number is valid and not `PLACE_WHITE`.
fn read_icon(icon_id: i32) -> Option<Icon> {
    if IconResourceIds(icon_id).is_valid() && icon_id != PLACE_WHITE {
        Some(Icon {
            icon_id: Some(IconResourceIds(icon_id)),
            ..Default::default()
        })
    } else {
        None
    }
}

/// `StructTraits<composebox_query::mojom::ModelConfigDataView, omnibox::ModelConfig>`.
pub struct ModelConfigTraits;

impl ModelConfigTraits {
    /// `StructTraits::model`: the model key.
    pub fn model(config: &ModelConfig) -> ModelKey {
        config.model_key()
    }

    /// `StructTraits::menu_label`.
    pub fn menu_label(config: &ModelConfig) -> &str {
        config.menu_label()
    }

    /// `StructTraits::hint_text`.
    pub fn hint_text(config: &ModelConfig) -> &str {
        config.hint_text()
    }

    /// `StructTraits::aim_url_params`: a copy of the parameters.
    pub fn aim_url_params(config: &ModelConfig) -> Vec<UrlParam> {
        config.aim_url_params.clone()
    }

    /// `StructTraits::menu_tooltip`.
    pub fn menu_tooltip(config: &ModelConfig) -> &str {
        config.menu_tooltip()
    }

    /// `StructTraits::icon`.
    pub fn icon(config: &ModelConfig) -> i32 {
        icon_number(config.icon.as_ref())
    }

    /// The mojom form, built from the getters above.
    pub fn to_mojom(config: &ModelConfig) -> mojom::ModelConfig {
        mojom::ModelConfig {
            model: Self::model(config),
            menu_label: Self::menu_label(config).to_owned(),
            hint_text: Self::hint_text(config).to_owned(),
            aim_url_params: Self::aim_url_params(config)
                .iter()
                .map(AimUrlParamTraits::to_mojom)
                .collect(),
            menu_tooltip: Self::menu_tooltip(config).to_owned(),
            icon: Self::icon(config),
        }
    }

    /// `StructTraits::Read`. `None` if the model key is not positive, or a
    /// parameter does not read.
    pub fn read(data: mojom::ModelConfig) -> Option<ModelConfig> {
        if data.model <= 0 {
            return None;
        }
        let aim_url_params = data
            .aim_url_params
            .into_iter()
            .map(AimUrlParamTraits::read)
            .collect::<Option<Vec<_>>>()?;
        let mut output = ModelConfig {
            model_key: Some(data.model),
            menu_label: Some(data.menu_label),
            hint_text: Some(data.hint_text),
            aim_url_params,
            menu_tooltip: Some(data.menu_tooltip),
            ..Default::default()
        };
        output.icon = read_icon(data.icon);
        Some(output)
    }
}

/// `StructTraits<composebox_query::mojom::SectionConfigDataView, omnibox::SectionConfig>`.
pub struct SectionConfigTraits;

impl SectionConfigTraits {
    /// `StructTraits::header`.
    pub fn header(config: &SectionConfig) -> &str {
        config.header()
    }

    /// The mojom form.
    pub fn to_mojom(config: &SectionConfig) -> mojom::SectionConfig {
        mojom::SectionConfig {
            header: Self::header(config).to_owned(),
        }
    }

    /// `StructTraits::Read`. Reading a string cannot fail here.
    pub fn read(data: mojom::SectionConfig) -> Option<SectionConfig> {
        Some(SectionConfig {
            header: Some(data.header),
            ..Default::default()
        })
    }
}

/// `StructTraits<composebox_query::mojom::InputTypeConfigDataView,
/// omnibox::InputTypeConfig>`.
pub struct InputTypeConfigTraits;

impl InputTypeConfigTraits {
    /// `StructTraits::input_type`.
    pub fn input_type(config: &InputTypeConfig) -> InputType {
        config.input_type()
    }

    /// `StructTraits::menu_label`.
    pub fn menu_label(config: &InputTypeConfig) -> &str {
        config.menu_label()
    }

    /// The mojom form.
    pub fn to_mojom(config: &InputTypeConfig) -> mojom::InputTypeConfig {
        mojom::InputTypeConfig {
            input_type: InputTypeEnumTraits::to_mojom(Self::input_type(config)),
            menu_label: Self::menu_label(config).to_owned(),
        }
    }

    /// `StructTraits::Read`. The enum is typed, so the read cannot fail.
    pub fn read(data: mojom::InputTypeConfig) -> Option<InputTypeConfig> {
        Some(InputTypeConfig {
            input_type: Some(InputTypeEnumTraits::from_mojom(data.input_type)),
            menu_label: Some(data.menu_label),
            ..Default::default()
        })
    }
}

/// `StructTraits<composebox_query::mojom::InputStateDataView, omnibox::InputState>`.
pub struct InputStateTraits;

impl InputStateTraits {
    /// `StructTraits::allowed_models`.
    pub fn allowed_models(input: &InputState) -> &[ModelKey] {
        &input.allowed_models
    }

    /// `StructTraits::allowed_tools`.
    pub fn allowed_tools(input: &InputState) -> &[ToolKey] {
        &input.allowed_tools
    }

    /// `StructTraits::allowed_input_types`.
    pub fn allowed_input_types(input: &InputState) -> &[InputType] {
        &input.allowed_input_types
    }

    /// `StructTraits::active_model`.
    pub fn active_model(input: &InputState) -> ModelKey {
        input.active_model
    }

    /// `StructTraits::active_tool`.
    pub fn active_tool(input: &InputState) -> ToolKey {
        input.active_tool
    }

    /// `StructTraits::disabled_models`.
    pub fn disabled_models(input: &InputState) -> &[ModelKey] {
        &input.disabled_models
    }

    /// `StructTraits::disabled_tools`.
    pub fn disabled_tools(input: &InputState) -> &[ToolKey] {
        &input.disabled_tools
    }

    /// `StructTraits::disabled_input_types`.
    pub fn disabled_input_types(input: &InputState) -> &[InputType] {
        &input.disabled_input_types
    }

    /// `StructTraits::tool_configs`.
    pub fn tool_configs(input: &InputState) -> &[ToolConfig] {
        &input.tool_configs
    }

    /// `StructTraits::model_configs`.
    pub fn model_configs(input: &InputState) -> &[ModelConfig] {
        &input.model_configs
    }

    /// `StructTraits::input_type_configs`.
    pub fn input_type_configs(input: &InputState) -> &[InputTypeConfig] {
        &input.input_type_configs
    }

    /// `StructTraits::tools_section_config`.
    pub fn tools_section_config(input: &InputState) -> &Option<SectionConfig> {
        &input.tools_section_config
    }

    /// `StructTraits::model_section_config`.
    pub fn model_section_config(input: &InputState) -> &Option<SectionConfig> {
        &input.model_section_config
    }

    /// `StructTraits::hint_text`.
    pub fn hint_text(input: &InputState) -> &str {
        &input.hint_text
    }

    /// `StructTraits::max_inputs_by_type`.
    pub fn max_inputs_by_type(input: &InputState) -> &BTreeMap<InputType, i32> {
        &input.max_inputs_by_type
    }

    /// `StructTraits::max_total_inputs`.
    pub fn max_total_inputs(input: &InputState) -> i32 {
        input.max_total_inputs
    }

    /// `StructTraits::will_fulfill_in_aim`.
    pub fn will_fulfill_in_aim(input: &InputState) -> bool {
        input.will_fulfill_in_aim
    }

    /// The mojom form, built from the getters above.
    pub fn to_mojom(input: &InputState) -> mojom::InputState {
        mojom::InputState {
            allowed_models: Self::allowed_models(input).to_vec(),
            allowed_tools: Self::allowed_tools(input).to_vec(),
            allowed_input_types: Self::allowed_input_types(input)
                .iter()
                .map(|&t| InputTypeEnumTraits::to_mojom(t))
                .collect(),
            active_model: Self::active_model(input),
            active_tool: Self::active_tool(input),
            disabled_models: Self::disabled_models(input).to_vec(),
            disabled_tools: Self::disabled_tools(input).to_vec(),
            disabled_input_types: Self::disabled_input_types(input)
                .iter()
                .map(|&t| InputTypeEnumTraits::to_mojom(t))
                .collect(),
            tool_configs: Self::tool_configs(input)
                .iter()
                .map(ToolConfigTraits::to_mojom)
                .collect(),
            model_configs: Self::model_configs(input)
                .iter()
                .map(ModelConfigTraits::to_mojom)
                .collect(),
            input_type_configs: Self::input_type_configs(input)
                .iter()
                .map(InputTypeConfigTraits::to_mojom)
                .collect(),
            tools_section_config: Self::tools_section_config(input)
                .as_ref()
                .map(SectionConfigTraits::to_mojom),
            model_section_config: Self::model_section_config(input)
                .as_ref()
                .map(SectionConfigTraits::to_mojom),
            hint_text: Self::hint_text(input).to_owned(),
            max_inputs_by_type: Self::max_inputs_by_type(input)
                .iter()
                .map(|(&t, &n)| (InputTypeEnumTraits::to_mojom(t), n))
                .collect(),
            max_total_inputs: Self::max_total_inputs(input),
            will_fulfill_in_aim: Self::will_fulfill_in_aim(input),
        }
    }

    /// `StructTraits::Read`. `None` if the active model or tool is negative, if
    /// a list of keys has a negative key, or if an element does not read.
    pub fn read(data: mojom::InputState) -> Option<InputState> {
        if data.active_model < 0 || data.active_tool < 0 {
            return None;
        }
        let tools_section_config = match data.tools_section_config {
            Some(config) => Some(SectionConfigTraits::read(config)?),
            None => None,
        };
        let model_section_config = match data.model_section_config {
            Some(config) => Some(SectionConfigTraits::read(config)?),
            None => None,
        };
        let output = InputState {
            active_model: data.active_model,
            active_tool: data.active_tool,
            max_total_inputs: data.max_total_inputs,
            will_fulfill_in_aim: data.will_fulfill_in_aim,
            allowed_models: data.allowed_models,
            allowed_tools: data.allowed_tools,
            allowed_input_types: data
                .allowed_input_types
                .into_iter()
                .map(InputTypeEnumTraits::from_mojom)
                .collect(),
            disabled_models: data.disabled_models,
            disabled_tools: data.disabled_tools,
            disabled_input_types: data
                .disabled_input_types
                .into_iter()
                .map(InputTypeEnumTraits::from_mojom)
                .collect(),
            tool_configs: data
                .tool_configs
                .into_iter()
                .map(ToolConfigTraits::read)
                .collect::<Option<Vec<_>>>()?,
            model_configs: data
                .model_configs
                .into_iter()
                .map(ModelConfigTraits::read)
                .collect::<Option<Vec<_>>>()?,
            input_type_configs: data
                .input_type_configs
                .into_iter()
                .map(InputTypeConfigTraits::read)
                .collect::<Option<Vec<_>>>()?,
            tools_section_config,
            model_section_config,
            hint_text: data.hint_text,
            max_inputs_by_type: data
                .max_inputs_by_type
                .into_iter()
                .map(|(t, n)| (InputTypeEnumTraits::from_mojom(t), n))
                .collect(),
            ..Default::default()
        };
        if are_non_negative(&output.allowed_models)
            && are_non_negative(&output.allowed_tools)
            && are_non_negative(&output.disabled_models)
            && are_non_negative(&output.disabled_tools)
        {
            Some(output)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_proto::third_party::omnibox_proto::model_mode::ModelMode;
    use chromium_proto::third_party::omnibox_proto::tool_mode::ToolMode;
    use components_trusted_vault_s1::input_state::UNSPECIFIED_TOOL_KEY;

    use super::*;

    /// The mojom round trip of a tool config, as `SerializeAndDeserialize`.
    fn tool_round_trip(input: &ToolConfig) -> Option<ToolConfig> {
        ToolConfigTraits::read(ToolConfigTraits::to_mojom(input))
    }

    fn model_round_trip(input: &ModelConfig) -> Option<ModelConfig> {
        ModelConfigTraits::read(ModelConfigTraits::to_mojom(input))
    }

    fn input_state_round_trip(input: &InputState) -> Option<InputState> {
        InputStateTraits::read(InputStateTraits::to_mojom(input))
    }

    #[test]
    fn unknown_tool_and_model_keys_round_trip() {
        assert!(!ToolMode(999).is_valid());
        assert!(!ModelMode(999).is_valid());

        let tool_input = ToolConfig {
            tool_key: Some(999),
            menu_label: Some("Unknown Tool".to_owned()),
            ..Default::default()
        };
        let Some(tool_output) = tool_round_trip(&tool_input) else {
            panic!("tool config with key 999 must read");
        };
        assert_eq!(tool_output.tool_key(), 999);
        assert_eq!(tool_output.tool(), ToolMode::TOOL_MODE_UNSPECIFIED);
        assert_eq!(tool_output.menu_label(), "Unknown Tool");

        let model_input = ModelConfig {
            model_key: Some(999),
            menu_label: Some("Unknown Model".to_owned()),
            ..Default::default()
        };
        let Some(model_output) = model_round_trip(&model_input) else {
            panic!("model config with key 999 must read");
        };
        assert_eq!(model_output.model_key(), 999);
        assert_eq!(model_output.model(), ModelMode::MODEL_MODE_UNSPECIFIED);
        assert_eq!(model_output.menu_label(), "Unknown Model");

        let input = InputState {
            allowed_tools: vec![ToolMode::TOOL_MODE_DEEP_SEARCH.0, 999],
            allowed_models: vec![ModelMode::MODEL_MODE_GEMINI_PRO.0, 999],
            active_tool: 999,
            active_model: 999,
            disabled_tools: vec![999],
            disabled_models: vec![999],
            tool_configs: vec![tool_input],
            model_configs: vec![model_input],
            ..Default::default()
        };
        let Some(output) = input_state_round_trip(&input) else {
            panic!("input state with unknown keys must read");
        };
        assert_eq!(output.allowed_tools, input.allowed_tools);
        assert_eq!(output.allowed_models, input.allowed_models);
        assert_eq!(output.active_tool, 999);
        assert_eq!(output.active_model, 999);
        assert_eq!(output.disabled_tools, input.disabled_tools);
        assert_eq!(output.disabled_models, input.disabled_models);
        assert_eq!(output.tool_configs.len(), 1);
        assert_eq!(output.tool_configs.first().map(|c| c.tool_key()), Some(999));
        assert_eq!(output.model_configs.len(), 1);
        assert_eq!(
            output.model_configs.first().map(|c| c.model_key()),
            Some(999)
        );
    }

    #[test]
    fn keys_only_tool_and_model_config_round_trip() {
        let tool_input = ToolConfig {
            tool_key: Some(ToolMode::TOOL_MODE_IMAGE_GEN.0),
            menu_label: Some("Create images".to_owned()),
            ..Default::default()
        };
        let Some(tool_output) = tool_round_trip(&tool_input) else {
            panic!("tool config must read");
        };
        assert_eq!(tool_output.tool_key(), ToolMode::TOOL_MODE_IMAGE_GEN.0);
        assert_eq!(tool_output.tool(), ToolMode::TOOL_MODE_UNSPECIFIED);
        assert_eq!(tool_output.menu_label(), "Create images");

        let model_input = ModelConfig {
            model_key: Some(ModelMode::MODEL_MODE_GEMINI_PRO.0),
            menu_label: Some("Thinking".to_owned()),
            ..Default::default()
        };
        let Some(model_output) = model_round_trip(&model_input) else {
            panic!("model config must read");
        };
        assert_eq!(model_output.model_key(), ModelMode::MODEL_MODE_GEMINI_PRO.0);
        assert_eq!(model_output.model(), ModelMode::MODEL_MODE_UNSPECIFIED);
        assert_eq!(model_output.menu_label(), "Thinking");
    }

    #[test]
    fn tool_and_model_configs_reject_non_positive_keys() {
        for key in [0, -1] {
            let tool_input = ToolConfig {
                tool_key: Some(key),
                ..Default::default()
            };
            assert!(tool_round_trip(&tool_input).is_none(), "{key}");

            let model_input = ModelConfig {
                model_key: Some(key),
                ..Default::default()
            };
            assert!(model_round_trip(&model_input).is_none(), "{key}");
        }
    }

    #[test]
    fn input_state_rejects_negative_keys() {
        let rejects = |mutate: fn(&mut InputState)| {
            let mut input = InputState::default();
            mutate(&mut input);
            input_state_round_trip(&input).is_none()
        };
        assert!(rejects(|state| state.active_tool = -1));
        assert!(rejects(|state| state.active_model = -1));
        assert!(rejects(|state| state.allowed_tools = vec![-1]));
        assert!(rejects(|state| state.allowed_models = vec![-1]));
        assert!(rejects(|state| state.disabled_tools = vec![-1]));
        assert!(rejects(|state| state.disabled_models = vec![-1]));
    }

    #[test]
    fn input_type_unknown_value() {
        let input = InputType(999);
        assert!(!input.is_valid());
        let output = InputTypeEnumTraits::from_mojom(InputTypeEnumTraits::to_mojom(input));
        assert_eq!(output, InputType::INPUT_TYPE_UNSPECIFIED);
    }

    #[test]
    fn input_type_invalid_mojom_value_cannot_be_built() {
        // The mojom enum is closed, so there is no value 999 to pass to
        // `from_mojom`. The wire layer rejects the number before it gets here.
        assert_eq!(mojom::InputType::from_i32(999), None);
    }

    #[test]
    fn model_config_with_icon() {
        let input = ModelConfig {
            model_key: Some(ModelMode::MODEL_MODE_GEMINI_REGULAR.0),
            menu_label: Some("Test Model".to_owned()),
            icon: Some(Icon {
                icon_id: Some(IconResourceIds::ACUTE),
                ..Default::default()
            }),
            ..Default::default()
        };
        let Some(output) = model_round_trip(&input) else {
            panic!("model config must read");
        };
        assert_eq!(output.model_key(), ModelMode::MODEL_MODE_GEMINI_REGULAR.0);
        assert_eq!(output.menu_label(), "Test Model");
        assert!(output.has_icon());
        assert_eq!(output.icon().icon_id(), IconResourceIds::ACUTE);
    }

    #[test]
    fn model_config_with_invalid_icon() {
        let input = ModelConfig {
            model_key: Some(ModelMode::MODEL_MODE_GEMINI_REGULAR.0),
            menu_label: Some("Test Model".to_owned()),
            icon: Some(Icon {
                icon_id: Some(IconResourceIds(999)),
                ..Default::default()
            }),
            ..Default::default()
        };
        let Some(output) = model_round_trip(&input) else {
            panic!("model config must read");
        };
        assert_eq!(output.model_key(), ModelMode::MODEL_MODE_GEMINI_REGULAR.0);
        assert_eq!(output.menu_label(), "Test Model");
        assert!(!output.has_icon());
    }

    #[test]
    fn tool_config_with_icon() {
        let input = ToolConfig {
            tool_key: Some(ToolMode::TOOL_MODE_DEEP_SEARCH.0),
            menu_label: Some("Test Tool".to_owned()),
            icon: Some(Icon {
                icon_id: Some(IconResourceIds::TRAVEL_EXPLORE),
                ..Default::default()
            }),
            ..Default::default()
        };
        let Some(output) = tool_round_trip(&input) else {
            panic!("tool config must read");
        };
        assert_eq!(output.tool_key(), ToolMode::TOOL_MODE_DEEP_SEARCH.0);
        assert_eq!(output.menu_label(), "Test Tool");
        assert!(output.has_icon());
        assert_eq!(output.icon().icon_id(), IconResourceIds::TRAVEL_EXPLORE);
    }

    #[test]
    fn tool_config_with_invalid_icon() {
        let input = ToolConfig {
            tool_key: Some(ToolMode::TOOL_MODE_DEEP_SEARCH.0),
            menu_label: Some("Test Tool".to_owned()),
            icon: Some(Icon {
                icon_id: Some(IconResourceIds(999)),
                ..Default::default()
            }),
            ..Default::default()
        };
        let Some(output) = tool_round_trip(&input) else {
            panic!("tool config must read");
        };
        assert_eq!(output.tool_key(), ToolMode::TOOL_MODE_DEEP_SEARCH.0);
        assert_eq!(output.menu_label(), "Test Tool");
        assert!(!output.has_icon());
    }

    #[test]
    fn tool_config_with_chip_a11y_label() {
        let input = ToolConfig {
            tool_key: Some(ToolMode::TOOL_MODE_CANVAS.0),
            chip_label: Some("Canvas".to_owned()),
            chip_a11y_label: Some("Canvas (active), click to remove".to_owned()),
            ..Default::default()
        };
        let Some(output) = tool_round_trip(&input) else {
            panic!("tool config must read");
        };
        assert_eq!(output.chip_label(), "Canvas");
        assert_eq!(output.chip_a11y_label(), "Canvas (active), click to remove");
    }

    #[test]
    fn context_upload_status_unknown_value_cannot_be_built() {
        // The mojom enum is closed, so 999 is not a value that can be passed
        // in. The C++ fallback to kNotUploaded has no call here.
        assert_eq!(mojom::ContextUploadStatus::from_i32(999), None);
        assert_eq!(
            ContextUploadStatusTraits::from_mojom(mojom::ContextUploadStatus::kNotUploaded),
            ContextUploadStatus::NotUploaded
        );
    }

    #[test]
    fn context_upload_error_type_unknown_value_cannot_be_built() {
        assert_eq!(mojom::ContextUploadErrorType::from_i32(999), None);
        assert_eq!(
            ContextUploadErrorTypeTraits::from_mojom(mojom::ContextUploadErrorType::kUnknown),
            ContextUploadErrorType::Unknown
        );
    }

    #[test]
    fn input_state_will_fulfill_in_aim() {
        let mut input = InputState::default();
        assert!(input.will_fulfill_in_aim);
        input.will_fulfill_in_aim = false;
        let Some(output) = input_state_round_trip(&input) else {
            panic!("input state must read");
        };
        assert!(!output.will_fulfill_in_aim);
        assert_eq!(output.active_tool, UNSPECIFIED_TOOL_KEY);
    }

    #[test]
    fn section_config_and_max_inputs_round_trip() {
        let mut input = InputState {
            tools_section_config: Some(SectionConfig {
                header: Some("Tools".to_owned()),
                ..Default::default()
            }),
            ..Default::default()
        };
        input
            .max_inputs_by_type
            .insert(InputType::INPUT_TYPE_LENS_IMAGE, 3);
        input.max_total_inputs = 7;
        let Some(output) = input_state_round_trip(&input) else {
            panic!("input state must read");
        };
        assert_eq!(
            output
                .tools_section_config
                .as_ref()
                .map(|c| c.header().to_owned()),
            Some("Tools".to_owned())
        );
        assert!(output.model_section_config.is_none());
        assert_eq!(
            output
                .max_inputs_by_type
                .get(&InputType::INPUT_TYPE_LENS_IMAGE),
            Some(&3)
        );
        assert_eq!(output.max_total_inputs, 7);
    }
}
