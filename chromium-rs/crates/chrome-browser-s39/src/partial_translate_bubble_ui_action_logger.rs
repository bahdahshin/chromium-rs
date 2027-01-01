// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/translate/partial_translate_bubble_ui_action_logger.{h,cc}`.
//!
//! `UMA_HISTOGRAM_ENUMERATION` records into the process histograms. Here the
//! caller passes the [`Histograms`] to record into.

use chromium_base::metrics::Histograms;

/// `kPartialTranslateBubbleUiEventHistogramName`.
pub const PARTIAL_TRANSLATE_BUBBLE_UI_EVENT_HISTOGRAM_NAME: &str =
    "Translate.PartialTranslateBubbleUiEvent";

/// `translate::PartialTranslateBubbleUiEvent`. The values are in
/// `enums.xml`, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PartialTranslateBubbleUiEvent {
    /// The Partial Translate bubble was shown to the user.
    BubbleShown = 0,
    /// The user clicked the target language tab to start a translation.
    TargetLanguageTabSelected = 1,
    /// The user clicked the source language tab to revert the translation.
    SourceLanguageTabSelected = 2,
    /// The user clicked the "Translate Full Page" button.
    TranslateFullPageButtonClicked = 3,
    /// The user clicked the "Close" [X] button.
    CloseButtonClicked = 4,
    /// The user clicked the "Try Again" button from the error view.
    TryAgainButtonClicked = 5,
    /// The user clicked the "Page is Not in {Source Language}" item in the
    /// options menu.
    ChangeSourceLanguageOptionClicked = 6,
    /// The user clicked the "Choose Another Language" item in the options menu.
    ChangeTargetLanguageOptionClicked = 7,
    /// The user made a selection in the source language combobox.
    SourceLanguageMenuItemClicked = 8,
    /// The user made a selection in the target language combobox.
    TargetLanguageMenuItemClicked = 9,
    /// The user clicked the "Reset" button from the source language selection
    /// view.
    SourceLanguageResetButtonClicked = 10,
    /// The user clicked the "Reset" button from the target language selection
    /// view.
    TargetLanguageResetButtonClicked = 11,
    /// The user clicked the "Done" button from the source language selection
    /// view.
    SourceLanguageSelectionDoneButtonClicked = 12,
    /// The user clicked the "Translate" button from the source language
    /// selection view.
    SourceLanguageSelectionTranslateButtonClicked = 13,
    /// The user clicked the "Done" button from the target language selection
    /// view.
    TargetLanguageSelectionDoneButtonClicked = 14,
    /// The user clicked the "Translate" button from the target language
    /// selection view.
    TargetLanguageSelectionTranslateButtonClicked = 15,
}

/// `kMaxValue`: the last value of the enum.
pub const PARTIAL_TRANSLATE_BUBBLE_UI_EVENT_MAX_VALUE: PartialTranslateBubbleUiEvent =
    PartialTranslateBubbleUiEvent::TargetLanguageSelectionTranslateButtonClicked;

/// `ReportPartialTranslateBubbleUiAction`: records `action` in the histogram.
pub fn report_partial_translate_bubble_ui_action(
    histograms: &Histograms,
    action: PartialTranslateBubbleUiEvent,
) {
    histograms.record(
        PARTIAL_TRANSLATE_BUBBLE_UI_EVENT_HISTOGRAM_NAME,
        action as i64,
    );
}
