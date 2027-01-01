// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The states of the ink drop animation, `views::InkDropState`
//! (`ui/views/animation/ink_drop_state.h` and `.cc`).

use std::fmt::{self, Write};

/// The states that the ink drop animation can be animated to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InkDropState {
    /// The ink drop is not visible.
    Hidden,
    /// The view is being interacted with but the action to be triggered has
    /// not yet been determined, e.g. a mouse button down.
    ActionPending,
    /// The quick action for the view has been triggered, e.g. a tap gesture
    /// or a mouse click on a button.
    ActionTriggered,
    /// A view is being interacted with and the pending action will be a
    /// secondary action, e.g. a long press.
    AlternateActionPending,
    /// The alternate action for the view has been triggered, e.g. a long
    /// press release to bring up a menu.
    AlternateActionTriggered,
    /// An active state for a view that is not currently being interacted
    /// with, e.g. a pressed button that is showing a menu.
    Activated,
    /// A previously active state has been toggled to inactive, e.g. a drop
    /// down menu is closed.
    Deactivated,
}

impl InkDropState {
    /// The name of the state, as `ToString` gives it.
    pub fn as_str(self) -> &'static str {
        match self {
            InkDropState::Hidden => "HIDDEN",
            InkDropState::ActionPending => "ACTION_PENDING",
            InkDropState::ActionTriggered => "ACTION_TRIGGERED",
            InkDropState::AlternateActionPending => "ALTERNATE_ACTION_PENDING",
            InkDropState::AlternateActionTriggered => "ALTERNATE_ACTION_TRIGGERED",
            InkDropState::Activated => "ACTIVATED",
            InkDropState::Deactivated => "DEACTIVATED",
        }
    }
}

/// Returns a human readable name for `state`. Useful for logging.
pub fn to_string(state: InkDropState) -> String {
    state.as_str().to_string()
}

/// Writes the name of `state`, as `PrintTo` does for test output. The C++
/// definition is in `ui/views/animation/test/ink_drop_utils.cc`.
pub fn print_to(state: InkDropState, out: &mut dyn Write) -> fmt::Result {
    out.write_str(&to_string(state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_gives_the_c_names() {
        assert_eq!(to_string(InkDropState::Hidden), "HIDDEN");
        assert_eq!(to_string(InkDropState::ActionPending), "ACTION_PENDING");
        assert_eq!(to_string(InkDropState::ActionTriggered), "ACTION_TRIGGERED");
        assert_eq!(
            to_string(InkDropState::AlternateActionPending),
            "ALTERNATE_ACTION_PENDING"
        );
        assert_eq!(
            to_string(InkDropState::AlternateActionTriggered),
            "ALTERNATE_ACTION_TRIGGERED"
        );
        assert_eq!(to_string(InkDropState::Activated), "ACTIVATED");
        assert_eq!(to_string(InkDropState::Deactivated), "DEACTIVATED");
    }

    #[test]
    fn print_to_writes_the_name() {
        let mut out = String::new();
        print_to(InkDropState::Activated, &mut out).expect("writing to a String");
        assert_eq!(out, "ACTIVATED");
    }
}
