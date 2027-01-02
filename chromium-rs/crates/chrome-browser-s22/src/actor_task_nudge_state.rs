// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/actor/ui/states/actor_task_nudge_state.h`.

/// The text of the actor task nudge. The C++ `ActorTaskNudgeState::Text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    /// Default/no text.
    Default = 0,
    /// `Needs attention` text.
    NeedsAttention = 1,
    /// OBSOLETE. `Multiple tasks need attention` text.
    MultipleTasksNeedAttention = 2,
    /// `Complete Tasks` text.
    CompleteTasks = 3,
}

impl Text {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::CompleteTasks;
}

/// The state of the actor task nudge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorTaskNudgeState {
    /// The text that is shown.
    pub text: Text,
}

impl Default for ActorTaskNudgeState {
    fn default() -> Self {
        Self {
            text: Text::Default,
        }
    }
}

/// `ToString`: the name of the state.
///
/// # Panics
///
/// Panics for [`Text::MultipleTasksNeedAttention`], which is deprecated. In
/// debug builds, the check fails first. The C++ `NOTREACHED()` ends the process
/// the same way.
pub fn to_string(state: &ActorTaskNudgeState) -> &'static str {
    debug_assert_ne!(
        state.text,
        Text::MultipleTasksNeedAttention,
        "MultipleTasksNeedAttention state is deprecated."
    );
    match state.text {
        Text::Default => "Default",
        Text::NeedsAttention => "NeedsAttention",
        Text::CompleteTasks => "CompleteTasks",
        Text::MultipleTasksNeedAttention => {
            panic!("NOTREACHED: MultipleTasksNeedAttention state is deprecated")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_has_default_text() {
        assert_eq!(ActorTaskNudgeState::default().text, Text::Default);
    }

    #[test]
    fn to_string_names_each_state() {
        let named = |text| to_string(&ActorTaskNudgeState { text });
        assert_eq!(named(Text::Default), "Default");
        assert_eq!(named(Text::NeedsAttention), "NeedsAttention");
        assert_eq!(named(Text::CompleteTasks), "CompleteTasks");
    }

    #[test]
    fn max_value_is_complete_tasks() {
        assert_eq!(Text::MAX_VALUE, Text::CompleteTasks);
        assert_eq!(Text::MAX_VALUE as i32, 3);
    }
}
