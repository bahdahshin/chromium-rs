// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/mahi/public/cpp/mahi_util.h` and `.cc`.

use ui_base_s1::class_property::ClassProperty;

use crate::mahi_types::MahiActionType;

/// `kMahiContentExtractionTriggeringLatency`: a histogram name.
pub const MAHI_CONTENT_EXTRACTION_TRIGGERING_LATENCY: &str =
    "ChromeOS.Mahi.ContentExtraction.TriggeringLatency";
/// `kMahiContextMenuActivated`: a histogram name.
pub const MAHI_CONTEXT_MENU_ACTIVATED: &str = "ChromeOS.Mahi.ContextMenuView.Activated";
/// `kMahiContextMenuActivatedFailed`: a histogram name.
pub const MAHI_CONTEXT_MENU_ACTIVATED_FAILED: &str =
    "ChromeOS.Mahi.ContextMenuView.ActivatedFailed";

/// `mahi::ButtonType`. The values are the ones of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ButtonType {
    Summary = 0,
    Outline = 1,
    Settings = 2,
    QA = 3,
    Elucidation = 4,
    SummaryOfSelection = 5,
}

impl ButtonType {
    /// `kMaxValue`.
    pub const MAX_VALUE: ButtonType = ButtonType::SummaryOfSelection;
}

/// `mahi::SelectedTextState`. The values are the ones of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SelectedTextState {
    Unknown = 0,
    Eligible = 1,
    Empty = 2,
    TooShort = 3,
    TooLong = 4,
}

impl SelectedTextState {
    /// `kMaxValue`.
    pub const MAX_VALUE: SelectedTextState = SelectedTextState::TooLong;
}

/// `mahi::MatchButtonTypeToActionType`.
pub fn match_button_type_to_action_type(button_type: ButtonType) -> MahiActionType {
    match button_type {
        ButtonType::Summary => MahiActionType::Summary,
        ButtonType::Outline => MahiActionType::Outline,
        ButtonType::Settings => MahiActionType::Settings,
        ButtonType::QA => MahiActionType::QA,
        ButtonType::Elucidation => MahiActionType::Elucidation,
        ButtonType::SummaryOfSelection => MahiActionType::SummaryOfSelection,
    }
}

/// `mahi::kIsMahiMenuKey`: a class property with default `false`.
pub static IS_MAHI_MENU_KEY: ClassProperty<bool> = ClassProperty::new(false, "kIsMahiMenuKey");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_names_match_the_cpp() {
        assert_eq!(
            MAHI_CONTENT_EXTRACTION_TRIGGERING_LATENCY,
            "ChromeOS.Mahi.ContentExtraction.TriggeringLatency"
        );
        assert_eq!(
            MAHI_CONTEXT_MENU_ACTIVATED,
            "ChromeOS.Mahi.ContextMenuView.Activated"
        );
        assert_eq!(
            MAHI_CONTEXT_MENU_ACTIVATED_FAILED,
            "ChromeOS.Mahi.ContextMenuView.ActivatedFailed"
        );
    }

    #[test]
    fn button_types_map_to_action_types() {
        assert_eq!(
            match_button_type_to_action_type(ButtonType::Summary),
            MahiActionType::Summary
        );
        assert_eq!(
            match_button_type_to_action_type(ButtonType::Outline),
            MahiActionType::Outline
        );
        assert_eq!(
            match_button_type_to_action_type(ButtonType::Settings),
            MahiActionType::Settings
        );
        assert_eq!(
            match_button_type_to_action_type(ButtonType::QA),
            MahiActionType::QA
        );
        assert_eq!(
            match_button_type_to_action_type(ButtonType::Elucidation),
            MahiActionType::Elucidation
        );
        assert_eq!(
            match_button_type_to_action_type(ButtonType::SummaryOfSelection),
            MahiActionType::SummaryOfSelection
        );
    }

    #[test]
    fn max_values_and_numbers() {
        assert_eq!(ButtonType::MAX_VALUE as i32, 5);
        assert_eq!(SelectedTextState::MAX_VALUE as i32, 4);
        assert_eq!(SelectedTextState::Unknown as i32, 0);
        assert_eq!(ButtonType::Summary as i32, 0);
    }

    #[test]
    fn is_mahi_menu_key_defaults_to_false() {
        assert!(!IS_MAHI_MENU_KEY.default_value);
        assert_eq!(IS_MAHI_MENU_KEY.name, "kIsMahiMenuKey");
        assert!(!IS_MAHI_MENU_KEY.cascading);
    }
}
