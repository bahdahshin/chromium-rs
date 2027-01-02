// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/actor/ui/actor_ui_metrics_types.h`.
//!
//! The C++ `kMaxValue` enumerators are associated constants named `MAX_VALUE`.
//! Each enum keeps the C++ values.

/// `ActorUiTabControllerError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ActorUiTabControllerError {
    RequestedForNonExistentTab = 0,
    CallbackError = 1,
}

impl ActorUiTabControllerError {
    /// `kMaxValue`, which is `kCallbackError`.
    pub const MAX_VALUE: Self = Self::CallbackError;
}

/// `ComputedTargetResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ComputedTargetResult {
    Success = 0,
    MissingActorTabData = 1,
    MissingAnnotatedPageContent = 2,
    TargetNotResolvedInApc = 3,
}

impl ComputedTargetResult {
    /// `kMaxValue`, which is `kTargetNotResolvedInApc`.
    pub const MAX_VALUE: Self = Self::TargetNotResolvedInApc;
}

/// `RendererResolvedTargetResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum RendererResolvedTargetResult {
    Success = 0,
    MissingActorTabData = 1,
    RendererResolvedTargetHasNoValue = 2,
}

impl RendererResolvedTargetResult {
    /// `kMaxValue`, which is `kRendererResolvedTargetHasNoValue`.
    pub const MAX_VALUE: Self = Self::RendererResolvedTargetHasNoValue;
}

/// `ModelPageTargetType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ModelPageTargetType {
    DomNode = 0,
    Point = 1,
}

impl ModelPageTargetType {
    /// `kMaxValue`, which is `kPoint`.
    pub const MAX_VALUE: Self = Self::Point;
}

/// `ActorUiTaskIconError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ActorUiTaskIconError {
    /// Counts the number of times we try to create a task list bubble row for
    /// an invalid task id. Invalid meaning not in active or inactive task
    /// records.
    BubbleTaskDoesntExist = 0,
    /// Counts the number of times we try to create a task icon/nudge for an
    /// invalid task id. Invalid meaning not in active or inactive task records.
    NudgeTaskDoesntExist = 1,
}

impl ActorUiTaskIconError {
    /// `kMaxValue`, which is `kNudgeTaskDoesntExist`.
    pub const MAX_VALUE: Self = Self::NudgeTaskDoesntExist;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_values_are_the_last_enumerators() {
        assert_eq!(ActorUiTabControllerError::MAX_VALUE as i32, 1);
        assert_eq!(ComputedTargetResult::MAX_VALUE as i32, 3);
        assert_eq!(RendererResolvedTargetResult::MAX_VALUE as i32, 2);
        assert_eq!(ModelPageTargetType::MAX_VALUE as i32, 1);
        assert_eq!(ActorUiTaskIconError::MAX_VALUE as i32, 1);
    }
}
