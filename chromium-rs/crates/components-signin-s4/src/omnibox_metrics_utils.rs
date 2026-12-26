// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/common/omnibox_metrics_utils.h` and `.cc`: the
//! names of the tool and model modes, and the histograms of the omnibox popup.
//!
//! The UMA functions of C++ record to a [`Histograms`] that the caller passes,
//! since there is no global histogram state. Times are recorded in
//! milliseconds, as the stand-in for `UmaHistogramTimes` says.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_proto::third_party::omnibox_proto::model_mode::ModelMode;
use chromium_proto::third_party::omnibox_proto::tool_mode::ToolMode;
use components_trusted_vault_s1::input_state::{ModelKey, ToolKey};

/// `omnibox::ContextType`: the kind of a context item. The values are persisted
/// to logs, so they are not renumbered and never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContextType {
    Tab = 0,
    File = 1,
    Image = 2,
    ImageGen = 3,
    DeepResearch = 4,
    Canvas = 5,
    AutoModel = 6,
    ThinkingModel = 7,
    RegularModel = 8,
    ProNoGenUiModel = 9,
    Unknown = 10,
    Drive = 11,
}

impl ContextType {
    /// `kMaxValue`.
    pub const MAX_VALUE: ContextType = ContextType::Drive;
}

/// `omnibox::SingleTabMenuItemAction`. The values are persisted to logs, so they
/// are not renumbered and never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SingleTabMenuItemAction {
    RecentTabSelected = 0,
    RecentTabDeselected = 1,
    RecentTabSubmitted = 2,
    CurrentTabSelected = 3,
    CurrentTabDeselected = 4,
    CurrentTabSubmitted = 5,
}

impl SingleTabMenuItemAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: SingleTabMenuItemAction = SingleTabMenuItemAction::CurrentTabSubmitted;
}

/// `omnibox::ResultToContentReadyEarlyExitReason`. The values are persisted to
/// logs, so they are not renumbered and never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResultToContentReadyEarlyExitReason {
    Unspecified = 0,
    NoResultReadyTime = 1,
    VisualStateNotReady = 2,
}

impl ResultToContentReadyEarlyExitReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: ResultToContentReadyEarlyExitReason =
        ResultToContentReadyEarlyExitReason::VisualStateNotReady;
}

/// `omnibox::GetToolModeString`: the name of a tool mode, for metrics. An
/// unknown value is "Unspecified".
pub fn get_tool_mode_string(mode: ToolKey) -> String {
    let name = match ToolMode(mode) {
        ToolMode::TOOL_MODE_UNSPECIFIED => "Unspecified",
        ToolMode::TOOL_MODE_DEEP_SEARCH => "DeepSearch",
        ToolMode::TOOL_MODE_CANVAS => "Canvas",
        ToolMode::TOOL_MODE_GEMINI_PRO => "GeminiPro",
        ToolMode::TOOL_MODE_IMAGE_GEN => "ImageGen",
        ToolMode::TOOL_MODE_DEEP_BROWSE => "DeepBrowse",
        ToolMode::TOOL_MODE_IMAGE_GEN_SELFIE => "ImageGenSelfie",
        ToolMode::TOOL_MODE_IMAGE_GEN_UPLOAD => "ImageGenUpload",
        ToolMode::TOOL_MODE_DISABLE_SUGGEST => "DisableSuggest",
        ToolMode::TOOL_MODE_AIM => "Aim",
        ToolMode::TOOL_MODE_AIM_GEN_PROMPT => "AimGenPrompt",
        ToolMode::TOOL_MODE_AGENT_TASK => "AgentTask",
        ToolMode::TOOL_MODE_SEARCH_MORE => "SearchMore",
        ToolMode::TOOL_MODE_FLAGSHIP => "Flagship",
        _ => "Unspecified",
    };
    name.to_owned()
}

/// `omnibox::GetModelModeString`: the name of a model mode, for metrics. An
/// unknown value is "Unspecified".
pub fn get_model_mode_string(mode: ModelKey) -> String {
    let name = match ModelMode(mode) {
        ModelMode::MODEL_MODE_UNSPECIFIED => "Unspecified",
        ModelMode::MODEL_MODE_GEMINI_REGULAR => "GeminiRegular",
        ModelMode::MODEL_MODE_GEMINI_PRO => "GeminiPro",
        ModelMode::MODEL_MODE_GEMINI_PRO_AUTOROUTE => "GeminiProAutoroute",
        ModelMode::MODEL_MODE_GEMINI_PRO_NO_GEN_UI => "GeminiProNoGenUi",
        ModelMode::MODEL_MODE_GEMINI_FLASH_LATEST => "GeminiFlashLatest",
        ModelMode::MODEL_MODE_GEMINI_PRO_LATEST => "GeminiProLatest",
        ModelMode::MODEL_MODE_GEMINI_PREVIEW => "GeminiPreview",
        ModelMode::MODEL_MODE_AIM_MODEL_ALFA => "AimModelAlfa",
        ModelMode::MODEL_MODE_AIM_MODEL_BRAVO => "AimModelBravo",
        ModelMode::MODEL_MODE_AIM_MODEL_CHARLIE => "AimModelCharlie",
        ModelMode::MODEL_MODE_AIM_MODEL_DELTA => "AimModelDelta",
        ModelMode::MODEL_MODE_AIM_MODEL_ECHO => "AimModelEcho",
        ModelMode::MODEL_MODE_AIM_MODEL_FOXTROT => "AimModelFoxtrot",
        ModelMode::MODEL_MODE_AIM_MODEL_GOLF => "AimModelGolf",
        ModelMode::MODEL_MODE_AIM_MODEL_HOTEL => "AimModelHotel",
        ModelMode::MODEL_MODE_AIM_MODEL_INDIA => "AimModelIndia",
        ModelMode::MODEL_MODE_AIM_MODEL_JULIETT => "AimModelJuliett",
        ModelMode::MODEL_MODE_AIM_MODEL_KILO => "AimModelKilo",
        ModelMode::MODEL_MODE_AIM_MODEL_LIMA => "AimModelLima",
        ModelMode::MODEL_MODE_AIM_MODEL_MIKE => "AimModelMike",
        ModelMode::MODEL_MODE_AIM_MODEL_NOVEMBER => "AimModelNovember",
        ModelMode::MODEL_MODE_AIM_MODEL_OSCAR => "AimModelOscar",
        ModelMode::MODEL_MODE_AIM_MODEL_PAPA => "AimModelPapa",
        ModelMode::MODEL_MODE_AIM_MODEL_QUEBEC => "AimModelQuebec",
        ModelMode::MODEL_MODE_AIM_MODEL_ROMEO => "AimModelRomeo",
        ModelMode::MODEL_MODE_AIM_MODEL_SIERRA => "AimModelSierra",
        ModelMode::MODEL_MODE_AIM_MODEL_TANGO => "AimModelTango",
        ModelMode::MODEL_MODE_AIM_MODEL_UNIFORM => "AimModelUniform",
        ModelMode::MODEL_MODE_AIM_MODEL_VICTOR => "AimModelVictor",
        ModelMode::MODEL_MODE_AIM_MODEL_WHISKEY => "AimModelWhiskey",
        ModelMode::MODEL_MODE_AIM_MODEL_XRAY => "AimModelXray",
        ModelMode::MODEL_MODE_AIM_MODEL_YANKEE => "AimModelYankee",
        ModelMode::MODEL_MODE_AIM_MODEL_ZULU => "AimModelZulu",
        _ => "Unspecified",
    };
    name.to_owned()
}

/// `omnibox::GetContextTypeString`: the name of a context type, for metrics.
pub fn get_context_type_string(context_type: ContextType) -> String {
    let name = match context_type {
        ContextType::Tab => "Tab",
        ContextType::File => "File",
        ContextType::Image => "Image",
        ContextType::ImageGen => "ImageGen",
        ContextType::DeepResearch => "DeepResearch",
        ContextType::Drive => "Drive",
        ContextType::Canvas => "Canvas",
        ContextType::AutoModel => "AutoModel",
        ContextType::ThinkingModel => "ThinkingModel",
        ContextType::RegularModel => "RegularModel",
        ContextType::ProNoGenUiModel => "ProNoGenUiModel",
        ContextType::Unknown => "Unknown",
    };
    name.to_owned()
}

/// `omnibox::LogResultToContentReadyEarlyExitReason`: records the reason under
/// `<prefix>.ResultToContentReadyEarlyExitReason`.
pub fn log_result_to_content_ready_early_exit_reason(
    histograms: &Histograms,
    reason: ResultToContentReadyEarlyExitReason,
    prefix: &str,
) {
    histograms.record(
        &format!("{prefix}.ResultToContentReadyEarlyExitReason"),
        reason as i64,
    );
}

/// `omnibox::RecordPopupShowToPaintDuration`: records the time from showing the
/// WebUI omnibox popup to its paint, as `<prefix>.ShowToPaint.Duration`.
///
/// When `is_first_show` is true, the time is also recorded as
/// `<prefix>.ShowToPaint.Duration.FirstShow`. If `taken_from_other_window` is
/// set (popup sharing enabled), that first show is also split into `Taken` or
/// `Created`.
pub fn record_popup_show_to_paint_duration(
    histograms: &Histograms,
    prefix: &str,
    delta: TimeDelta,
    is_first_show: bool,
    taken_from_other_window: Option<bool>,
) {
    let millis = delta.in_millis();
    histograms.record(&format!("{prefix}.ShowToPaint.Duration"), millis);
    if !is_first_show {
        return;
    }
    histograms.record(&format!("{prefix}.ShowToPaint.Duration.FirstShow"), millis);
    // Splits the first show in this window by whether the page was already
    // loaded in another window.
    if let Some(taken) = taken_from_other_window {
        let split = if taken { "Taken" } else { "Created" };
        histograms.record(
            &format!("{prefix}.ShowToPaint.Duration.FirstShow.{split}"),
            millis,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_unknown_modes_are_unspecified() {
        assert_eq!(get_tool_mode_string(-1), "Unspecified");
        assert_eq!(get_tool_mode_string(1), "DeepSearch");
        assert_eq!(get_model_mode_string(999), "Unspecified");
        assert_eq!(
            get_model_mode_string(ModelMode::MODEL_MODE_AIM_MODEL_ZULU.0),
            "AimModelZulu"
        );
    }

    #[test]
    fn context_type_names() {
        assert_eq!(get_context_type_string(ContextType::Drive), "Drive");
        assert_eq!(get_context_type_string(ContextType::Unknown), "Unknown");
        assert_eq!(ContextType::MAX_VALUE, ContextType::Drive);
    }

    #[test]
    fn logs_early_exit_reason() {
        let histograms = Histograms::default();
        log_result_to_content_ready_early_exit_reason(
            &histograms,
            ResultToContentReadyEarlyExitReason::NoResultReadyTime,
            "Omnibox",
        );
        assert_eq!(
            histograms.samples("Omnibox.ResultToContentReadyEarlyExitReason"),
            vec![1]
        );
    }

    #[test]
    fn records_popup_duration_with_first_show_split() {
        let histograms = Histograms::default();
        let delta = TimeDelta::from_millis(42);
        record_popup_show_to_paint_duration(&histograms, "P", delta, true, Some(true));
        record_popup_show_to_paint_duration(&histograms, "P", delta, false, Some(false));
        assert_eq!(histograms.samples("P.ShowToPaint.Duration"), vec![42, 42]);
        assert_eq!(
            histograms.samples("P.ShowToPaint.Duration.FirstShow"),
            vec![42]
        );
        assert_eq!(
            histograms.samples("P.ShowToPaint.Duration.FirstShow.Taken"),
            vec![42]
        );
        assert!(histograms
            .samples("P.ShowToPaint.Duration.FirstShow.Created")
            .is_empty());
    }
}
