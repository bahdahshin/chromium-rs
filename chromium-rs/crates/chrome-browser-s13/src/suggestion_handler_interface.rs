// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/input_method/suggestion_handler_interface.h`.
//!
//! The C++ types `ui::ime::SuggestionDetails`, `ui::ime::AssistiveWindowButton`
//! and `AssistiveWindowProperties` are in no crate. They are associated types
//! of the trait. Strings for errors are written to `error`. `std::u16string` is
//! `[u16]`, which keeps unpaired surrogates as C++ does.

/// The methods of an input method engine that show suggestions.
pub trait SuggestionHandlerInterface {
    type SuggestionDetails;
    type AssistiveWindowButton;
    type AssistiveWindowProperties;

    /// Dismisses the suggestion window.
    fn dismiss_suggestion(&mut self, context_id: i32, error: &mut String) -> bool;

    /// Sets the text and shows the suggestion window.
    fn set_suggestion(
        &mut self,
        context_id: i32,
        details: &Self::SuggestionDetails,
        error: &mut String,
    ) -> bool;

    /// Commits the suggestion and hides the window.
    fn accept_suggestion(&mut self, context_id: i32, error: &mut String) -> bool;

    fn on_suggestions_changed(&mut self, suggestions: &[String]);

    /// Highlights or unhighlights an assistive button. No-op if `context_id`
    /// does not match or the engine is not active.
    fn set_button_highlighted(
        &mut self,
        context_id: i32,
        button: &Self::AssistiveWindowButton,
        highlighted: bool,
        error: &mut String,
    ) -> bool;

    /// Clicks a button in the assistive window.
    fn click_button(&mut self, button: &Self::AssistiveWindowButton);

    fn accept_suggestion_candidate(
        &mut self,
        context_id: i32,
        candidate: &[u16],
        delete_previous_utf16_len: usize,
        error: &mut String,
    ) -> bool;

    /// Shows or hides the assistive window. No-op if `context_id` does not
    /// match or the engine is not active.
    fn set_assistive_window_properties(
        &mut self,
        context_id: i32,
        assistive_window: &Self::AssistiveWindowProperties,
        error: &mut String,
    ) -> bool;

    /// Announces a message to the user by emitting a live region change event.
    fn announce(&mut self, message: &[u16]);
}
