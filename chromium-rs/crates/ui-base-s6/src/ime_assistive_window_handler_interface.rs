// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::IMEAssistiveWindowHandlerInterface` and `ash::Bounds`: the calls that
//! the input method makes to the assistive window (suggestions, highlighted
//! buttons and announcements). Port of
//! `ui/base/ime/ash/ime_assistive_window_handler_interface.h`.
//!
//! The C++ types of the window (`AssistiveWindowProperties`,
//! `SuggestionDetails`, `AssistiveWindowButton`) are in higher layers, so they
//! are associated types here. Methods that the C++ gives an empty default body
//! have an empty default here too.

use ui_gfx_s2::geometry::rect::Rect;

/// `ash::Bounds`: where the text of the application is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    /// Position of the cursor.
    pub caret: Rect,
    /// Position of the autocorrect span, or `caret` if not present.
    pub autocorrect: Rect,
}

/// `ash::IMEAssistiveWindowHandlerInterface`.
pub trait IMEAssistiveWindowHandlerInterface {
    /// `input_method::AssistiveWindowProperties`.
    type AssistiveWindowProperties;
    /// `ui::ime::SuggestionDetails`.
    type SuggestionDetails;
    /// `ui::ime::AssistiveWindowButton`.
    type AssistiveWindowButton;

    /// Called when showing or hiding the assistive window.
    fn set_assistive_window_properties(&mut self, _window: &Self::AssistiveWindowProperties) {}

    /// Shows a suggestion.
    fn show_suggestion(&mut self, _details: &Self::SuggestionDetails) {}

    /// Highlights or unhighlights an assistive button.
    fn set_button_highlighted(
        &mut self,
        _button: &Self::AssistiveWindowButton,
        _highlighted: bool,
    ) {
    }

    /// Accepts the suggestion `suggestion` (UTF-16).
    fn accept_suggestion(&mut self, _suggestion: &[u16]) {}

    /// Hides the suggestion.
    fn hide_suggestion(&mut self) {}

    /// The current suggestion text (UTF-16).
    fn get_suggestion_text(&self) -> Vec<u16>;

    /// The length of the confirmed part of the suggestion text.
    fn get_confirmed_length(&self) -> usize;

    /// Called when the application changes its caret bounds.
    fn set_bounds(&mut self, bounds: &Bounds);

    /// Called when the focus state of the text field changes.
    fn focus_state_changed(&mut self) {}

    /// Announces `message` (UTF-16) with the text-to-speech of the system.
    fn announce(&mut self, message: &[u16]);
}
