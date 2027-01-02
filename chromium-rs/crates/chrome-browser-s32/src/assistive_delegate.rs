// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/ash/input_method/assistive_delegate.h`.
//!
//! The header has no `.cc`. The C++ `base::WeakPtr<AssistiveDelegate>` is a
//! `Weak` of the trait object. The protected virtual destructor is the
//! implicit `Drop` of the implementer.

use std::rc::Weak;

use chromeos_ash_s41::assistive_suggestions::{AssistiveWindow, AssistiveWindowType};

/// `ui::ime::ButtonId`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonId {
    /// `kNone`.
    #[default]
    None,
    /// `kUndo`.
    Undo,
    /// `kAddToDictionary`.
    AddToDictionary,
    /// `kSmartInputsSettingLink`.
    SmartInputsSettingLink,
    /// `kSuggestion`.
    Suggestion,
    /// `kLearnMore`.
    LearnMore,
    /// `kIgnoreSuggestion`.
    IgnoreSuggestion,
}

/// `ui::ime::AssistiveWindowButton`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssistiveWindowButton {
    /// The button that was clicked.
    pub id: ButtonId,
    /// The type of the assistive window that has the button.
    pub window_type: AssistiveWindowType,
    /// The index of the suggestion. `usize::MAX` means none, as in the C++
    /// `size_t` value `-1`.
    pub suggestion_index: usize,
    /// The text that a screen reader announces.
    pub announce_string: Vec<u16>,
}

impl Default for AssistiveWindowButton {
    fn default() -> Self {
        Self {
            id: ButtonId::None,
            window_type: AssistiveWindowType::None,
            suggestion_index: usize::MAX,
            announce_string: Vec::new(),
        }
    }
}

/// `ui::ime::AssistiveDelegate`: receives the clicks and the state changes of
/// the assistive windows.
pub trait AssistiveDelegate {
    /// Invoked when a button in an assistive window is clicked.
    fn assistive_window_button_clicked(&self, button: &AssistiveWindowButton);

    /// Invoked whenever there is a change to the suggestion state in the
    /// assistive window. If a new suggestion is shown, accepted, dismissed,
    /// updated, etc, then this method is invoked.
    fn assistive_window_changed(&self, window: &AssistiveWindow);

    /// Returns a weak pointer to this delegate. Assistive windows are owned by
    /// their widgets, which can outlive the delegate, so they must not hold a
    /// strong pointer to it.
    fn get_weak_ptr(&self) -> Weak<dyn AssistiveDelegate>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_button_has_no_suggestion() {
        let button = AssistiveWindowButton::default();
        assert_eq!(button.id, ButtonId::None);
        assert_eq!(button.window_type, AssistiveWindowType::None);
        assert_eq!(button.suggestion_index, usize::MAX);
        assert!(button.announce_string.is_empty());
    }
}
