// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/password_generation_util.{h,cc}`.
//!
//! The C++ namespace `autofill::password_generation` is not a module here: the
//! items are at the top level of this module.

use chromium_base::metrics::Histograms;
use chromium_mojom::mojo::public::mojom::base::text_direction::TextDirection;
use components_autofill_s3::unique_ids::FieldRendererId;
use components_autofill_s8::form_data::FormData;
use ui_gfx_s2::geometry::rect_f::RectF;

/// `kLengthSufficientForStrongLabel`: the minimum password length that allows
/// labeling the password as strong in the UI. It must stay in sync with
/// `LENGTH_SUFFICIENT_FOR_STRONG_LABEL` in `TouchToFillPasswordGenerationView.java`.
pub const LENGTH_SUFFICIENT_FOR_STRONG_LABEL: i32 = 12;

/// `PasswordGenerationEvent`: the events of the password generation process.
/// Do not remove items from this enum, as they are used for UMA stats.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordGenerationEvent {
    /// No Account creation form is detected.
    NO_SIGN_UP_DETECTED,
    /// Account creation form is detected.
    SIGN_UP_DETECTED,
    /// DEPRECATED: Password generation icon shown (old UI).
    DEPRECATED_ICON_SHOWN,
    /// DEPRECATED: Password generation bubble shown (old UI).
    DEPRECATED_BUBBLE_SHOWN,
    /// Password generation could be triggered if the user selects the
    /// appropriate element.
    GENERATION_AVAILABLE,
    /// DEPRECATED: the reports were triggered when the popup could have shown,
    /// not when it did show.
    DEPRECATED_GENERATION_POPUP_SHOWN,
    /// Generated password was accepted by the user.
    PASSWORD_ACCEPTED,
    /// DEPRECATED: the reports were triggered when the popup could have shown,
    /// not when it did show.
    DEPRECATED_EDITING_POPUP_SHOWN,
    /// Password was changed after generation.
    PASSWORD_EDITED,
    /// Generated password was deleted by the user.
    PASSWORD_DELETED,
    /// Password generation popup is shown after user focuses the appropriate
    /// password field.
    GENERATION_POPUP_SHOWN,
    /// User focused the password field containing the generated password.
    EDITING_POPUP_SHOWN,
    /// Generation enabled because autocomplete attributes for new-password is set.
    AUTOCOMPLETE_ATTRIBUTES_ENABLED_GENERATION,
    /// Generation is triggered by the user from the context menu.
    PASSWORD_GENERATION_CONTEXT_MENU_PRESSED,
    /// Context menu with generation item was shown.
    PASSWORD_GENERATION_CONTEXT_MENU_SHOWN,
    /// The generated password was removed from the field because a credential
    /// was autofilled.
    PASSWORD_DELETED_BY_AUTOFILLING,
    /// Number of enum entries, used for UMA histogram reporting.
    EVENT_ENUM_COUNT,
}

/// `PasswordGenerationType`: where the password generation was triggered.
/// Used to determine the histogram name for metrics reporting.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordGenerationType {
    /// The possibility for automatic generation was detected and the user
    /// requested the generation.
    kAutomatic,
    /// The possibility for automatic generation was not detected and the user
    /// manually requested the password generation.
    kManual,
    /// The possibility for automatic generation was detected and the password
    /// generation bottom sheet was automatically triggered without the user
    /// choice.
    kTouchToFill,
}

/// `PasswordGenerationUIData`.
#[derive(Clone, Debug, PartialEq)]
pub struct PasswordGenerationUIData {
    /// Location at which to display a popup, in the renderer's coordinate
    /// system. The popup is anchored at `bounds`.
    pub bounds: RectF,
    /// Maximum length of the generated password.
    pub max_length: i32,
    /// Name of the password field to which the generation popup is attached.
    pub generation_element: Vec<u16>,
    /// Renderer ID of the generation element.
    pub generation_element_id: FieldRendererId,
    /// Whether the generation element is `type=password`.
    pub is_generation_element_password_type: bool,
    /// Direction of the text for `generation_element`.
    pub text_direction: TextDirection,
    /// The form associated with the password field.
    pub form_data: FormData,
    /// Whether the password generation was rejected by the user.
    pub generation_rejected: bool,
}

impl PasswordGenerationUIData {
    /// `PasswordGenerationUIData(bounds, max_length, generation_element,
    /// generation_element_id, is_generation_element_password_type,
    /// text_direction, form_data, generation_rejected)`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        bounds: RectF,
        max_length: i32,
        generation_element: Vec<u16>,
        generation_element_id: FieldRendererId,
        is_generation_element_password_type: bool,
        text_direction: TextDirection,
        form_data: FormData,
        generation_rejected: bool,
    ) -> Self {
        Self {
            bounds,
            max_length,
            generation_element,
            generation_element_id,
            is_generation_element_password_type,
            text_direction,
            form_data,
            generation_rejected,
        }
    }
}

impl Default for PasswordGenerationUIData {
    fn default() -> Self {
        Self {
            bounds: RectF::default(),
            max_length: 0,
            generation_element: Vec::new(),
            generation_element_id: FieldRendererId::default(),
            is_generation_element_password_type: false,
            text_direction: TextDirection::UNKNOWN_DIRECTION,
            form_data: FormData::default(),
            generation_rejected: false,
        }
    }
}

/// `LogPasswordGenerationEvent(event)`: records `event` in the histogram
/// `PasswordGeneration.Event`. The C++ records in the global histogram
/// registry; the port takes the registry.
pub fn log_password_generation_event(histograms: &Histograms, event: PasswordGenerationEvent) {
    histograms.record("PasswordGeneration.Event", i64::from(event as i32));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_values_are_in_order() {
        assert_eq!(PasswordGenerationEvent::NO_SIGN_UP_DETECTED as i32, 0);
        assert_eq!(
            PasswordGenerationEvent::PASSWORD_DELETED_BY_AUTOFILLING as i32,
            15
        );
        assert_eq!(PasswordGenerationEvent::EVENT_ENUM_COUNT as i32, 16);
    }

    #[test]
    fn default_ui_data_has_unknown_direction() {
        let data = PasswordGenerationUIData::default();
        assert_eq!(data.text_direction, TextDirection::UNKNOWN_DIRECTION);
        assert!(!data.generation_rejected);
        assert_eq!(data.max_length, 0);
    }

    #[test]
    fn logging_records_the_event_number() {
        let histograms = Histograms::default();
        log_password_generation_event(&histograms, PasswordGenerationEvent::PASSWORD_EDITED);
        assert_eq!(histograms.samples("PasswordGeneration.Event"), vec![8]);
    }
}
