// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `autofill_trigger_source.{h,cc}`.

/// `AutofillSuggestionTriggerSource`, from `components/autofill/core/common/aliases.h`.
///
/// That header is outside this slice. The variants below are the ones the C++
/// switch in [`trigger_source_from_suggestion_trigger_source`] names. The switch
/// has no `default:` case, so these are all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutofillSuggestionTriggerSource {
    Unspecified,
    FormControlElementClicked,
    TextareaFocusedWithoutClick,
    ContentEditableClicked,
    TextFieldValueChanged,
    TextFieldDidReceiveKeyDown,
    OpenTextDataListChooser,
    PasswordManager,
    IOs,
    ComposeDialogLostFocus,
    ComposeDelayedProactiveNudge,
    PasswordManagerProcessedFocusedField,
    ManualFallbackPasswords,
    ProactivePasswordRecovery,
    GmailOneTimePasswordAvailable,
    Glic,
}

/// `AutofillTriggerSource`. The values are persisted in UMA, so the numbers
/// are kept. Deprecated values (3, 7, 8, 10) are not present.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AutofillTriggerSource {
    None = 0,
    Popup = 1,
    KeyboardAccessoryOrBottomSheet = 2,
    FormsSeen = 4,
    SelectOptionsChanged = 5,
    JavaScriptChangedAutofilledValue = 6,
    ManualFallback = 9,
    Devtools = 11,
    ScanCreditCard = 12,
    ProactivePasswordRecovery = 13,
    CreditCardSaveAndFill = 14,
    Glic = 15,
    ProgrammaticRefill = 16,
    OmniboxAutofill = 17,
    GmailOneTimePasswordAvailable = 18,
}

/// Maps the trigger of a suggestion to the trigger source of the fill.
///
/// `is_android` stands in for `BUILDFLAG(IS_ANDROID)`. On Android no popup
/// exists, so the keyboard accessory is the surface instead.
pub fn trigger_source_from_suggestion_trigger_source(
    suggestion_trigger_source: AutofillSuggestionTriggerSource,
    is_android: bool,
) -> AutofillTriggerSource {
    use AutofillSuggestionTriggerSource as S;
    match suggestion_trigger_source {
        S::Unspecified
        | S::FormControlElementClicked
        | S::TextareaFocusedWithoutClick
        | S::ContentEditableClicked
        | S::TextFieldValueChanged
        | S::TextFieldDidReceiveKeyDown
        | S::OpenTextDataListChooser
        | S::PasswordManager
        | S::IOs
        | S::ComposeDialogLostFocus
        | S::ComposeDelayedProactiveNudge
        | S::PasswordManagerProcessedFocusedField => {
            if is_android {
                AutofillTriggerSource::KeyboardAccessoryOrBottomSheet
            } else {
                AutofillTriggerSource::Popup
            }
        }
        // Manual fallbacks are both a suggestion trigger source (for example
        // from the context menu) and a trigger source (for the selected
        // suggestion).
        S::ManualFallbackPasswords => AutofillTriggerSource::ManualFallback,
        S::ProactivePasswordRecovery => AutofillTriggerSource::ProactivePasswordRecovery,
        S::GmailOneTimePasswordAvailable => AutofillTriggerSource::GmailOneTimePasswordAvailable,
        S::Glic => AutofillTriggerSource::Glic,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AutofillSuggestionTriggerSource as S;

    // The C++ file has no unit test. The expected values below are read from
    // its switch statement.

    #[test]
    fn popup_surfaces_map_to_popup_off_android() {
        for source in [
            S::Unspecified,
            S::FormControlElementClicked,
            S::TextareaFocusedWithoutClick,
            S::ContentEditableClicked,
            S::TextFieldValueChanged,
            S::TextFieldDidReceiveKeyDown,
            S::OpenTextDataListChooser,
            S::PasswordManager,
            S::IOs,
            S::ComposeDialogLostFocus,
            S::ComposeDelayedProactiveNudge,
            S::PasswordManagerProcessedFocusedField,
        ] {
            assert_eq!(
                trigger_source_from_suggestion_trigger_source(source, false),
                AutofillTriggerSource::Popup,
                "{source:?}"
            );
        }
    }

    #[test]
    fn popup_surfaces_map_to_keyboard_accessory_on_android() {
        for source in [
            S::Unspecified,
            S::FormControlElementClicked,
            S::PasswordManagerProcessedFocusedField,
        ] {
            assert_eq!(
                trigger_source_from_suggestion_trigger_source(source, true),
                AutofillTriggerSource::KeyboardAccessoryOrBottomSheet,
                "{source:?}"
            );
        }
    }

    #[test]
    fn dedicated_sources_map_to_their_own_trigger_on_every_platform() {
        for is_android in [false, true] {
            let map = |s| trigger_source_from_suggestion_trigger_source(s, is_android);
            assert_eq!(
                map(S::ManualFallbackPasswords),
                AutofillTriggerSource::ManualFallback
            );
            assert_eq!(
                map(S::ProactivePasswordRecovery),
                AutofillTriggerSource::ProactivePasswordRecovery
            );
            assert_eq!(
                map(S::GmailOneTimePasswordAvailable),
                AutofillTriggerSource::GmailOneTimePasswordAvailable
            );
            assert_eq!(map(S::Glic), AutofillTriggerSource::Glic);
        }
    }

    #[test]
    fn trigger_source_values_match_the_uma_numbers() {
        assert_eq!(AutofillTriggerSource::None as i32, 0);
        assert_eq!(AutofillTriggerSource::Popup as i32, 1);
        assert_eq!(AutofillTriggerSource::FormsSeen as i32, 4);
        assert_eq!(AutofillTriggerSource::ManualFallback as i32, 9);
        assert_eq!(AutofillTriggerSource::Devtools as i32, 11);
        assert_eq!(AutofillTriggerSource::OmniboxAutofill as i32, 17);
        assert_eq!(
            AutofillTriggerSource::GmailOneTimePasswordAvailable as i32,
            18
        );
    }
}
