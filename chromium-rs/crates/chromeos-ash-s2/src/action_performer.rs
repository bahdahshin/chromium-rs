// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/growth/action_performer.h`.
//!
//! This file is an interface only. The implementations are not in this crate.

use chromium_base::value::Dict;

/// `growth::ActionType`: the actions that the Growth framework can run. The values
/// come from Growth Campaigns, so they must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionType {
    /// Handled by surfaces such as Nudge, which dismiss in their own way.
    Dismiss = 0,
    InstallWebApp = 1,
    PinWebApp = 2,
    OpenUrl = 3,
    ShowNudge = 4,
    ShowNotification = 5,
    UpdateUserPref = 6,
    DryRun = 7,
}

/// `kMaxValue`: the last value of [`ActionType`].
pub const MAX_VALUE: ActionType = ActionType::DryRun;

/// `growth::ActionResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionResult {
    Success = 0,
    Failure = 1,
}

/// `growth::ActionResultReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionResultReason {
    Unknown = 0,
    ParsingActionFailed = 1,
    // For the InstallWebApp action.
    WebAppProviderNotAvailable = 2,
    WebAppInstallFailedOther = 3,
    // For the UpdateUserPref action.
    UpdateUserPrefFailed = 4,
}

/// `ActionPerformer::Callback`: receives the result and, optionally, the reason.
pub type ActionPerformerCallback = Box<dyn FnOnce(ActionResult, Option<ActionResultReason>)>;

/// `growth::ActionPerformer`: runs one kind of action.
pub trait ActionPerformer {
    /// Runs the action of `campaign_id` and `group_id`. `action_params` is `None`
    /// where the C++ passes a null pointer.
    fn run(
        &mut self,
        campaign_id: i32,
        group_id: Option<i32>,
        action_params: Option<&Dict>,
        callback: ActionPerformerCallback,
    );

    /// The type of action that this performer can run.
    fn action_type(&self) -> ActionType;
}
