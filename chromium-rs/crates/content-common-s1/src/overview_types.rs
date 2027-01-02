// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/wm/overview/overview_types.h`. The header holds only enums.

/// `OverviewAnimationType`: the overview mode animations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverviewAnimationType {
    None,
    /// Used to fade in the close button and label.
    EnterOverviewModeFadeIn,
    /// Used to fade out the label.
    ExitOverviewModeFadeOut,
    /// Used to show the informed restore dialog when entering Overview.
    ShowInformedRestoreDialogOnEnter,
    /// Used to position windows when entering/exiting overview mode and when a
    /// window is closed while overview mode is active.
    LayoutOverviewItemsOnEnter,
    LayoutOverviewItemsInOverview,
    LayoutOverviewItemsOnExit,
    /// Used to add an item to an active overview session using the spawn
    /// animation.
    SpawnItemInOverview,
    /// Used to restore windows to their original position when exiting overview
    /// mode.
    RestoreWindow,
    /// Same as `RestoreWindow` but apply the target at the end of the animation.
    RestoreWindowZero,
    /// Used to animate scaling down of a window that is about to get closed
    /// while overview mode is active.
    ClosingOverviewItem,
    /// Used to animate hiding of a window that is closed while overview mode is
    /// active.
    CloseOverviewItem,
    /// Used to animate windows upon entering or exiting overview mode to or
    /// from the home launcher.
    EnterFromHomeLauncher,
    ExitToHomeLauncher,
    /// Used to fade the drop target when dragging an application.
    DropTargetFade,
    /// Used to fade in the label which tells users they are in overview mode
    /// with no window in and out.
    NoRecentsFade,
    /// Used to fade in all windows when window drag starts or during window
    /// drag.
    OpacityOnWindowDrag,
    /// Used to fade out the saved desk grid when exiting overview mode.
    ExitOverviewModeSavedDeskGridFadeOut,
    /// Used to fade out the birch bar when existing overview mode.
    ExitOverviewModeBirchBarFadeOut,
}

/// `OverviewTransition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverviewTransition {
    /// Entering overview.
    Enter,
    /// Already in overview.
    InOverview,
    /// Exiting overview.
    Exit,
}

/// `OverviewEnterExitType`: the ways overview can be entered or exited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverviewEnterExitType {
    /// The default way. Windows animate from their initial bounds to the grid
    /// bounds. Windows that are not visible to the user do not get animated.
    /// This should always be the type when in clamshell mode.
    Normal,
    /// Enters overview immediately without animations, used when entering by
    /// dragging a window from the top of the screen or from the shelf, or by
    /// long pressing the overview button tray. Also used for crbug.com/1027179.
    /// Should not be used for exiting overview mode.
    ImmediateEnter,
    /// Enters overview immediately without animations. The overview controller
    /// does not move focus to the overview focus widget automatically. Behaves
    /// otherwise like `ImmediateEnter`.
    ImmediateEnterWithoutFocus,
    /// Exits overview immediately without animations. Used when performing the
    /// desk switch animation when the source desk is in overview mode and the
    /// target desk is not. Should not be used for entering overview mode.
    ImmediateExit,
    /// Fades all windows in to enter overview, for example from the home screen
    /// when all windows are minimized.
    FadeInEnter,
    /// Fades all windows out to exit overview. Minimizes windows on exit if
    /// needed, so that no delayed observer is needed to minimize them after the
    /// exit animations.
    FadeOutExit,
    /// Like `Normal`, but triggered from the full restore service while the
    /// login work is still being completed. Birch uses this to pick its timeout.
    InformedRestore,
}

/// `OverviewItemFillMode`: how an item fills its cell, by aspect ratio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverviewItemFillMode {
    /// Aspect ratio is between 1:2 and 2:1.
    Normal,
    /// Width to height ratio exceeds 2:1. The item has a 2:1 aspect ratio, and
    /// the rest of the item is filled with a backdrop.
    LetterBoxed,
    /// Width to height ratio exceeds 1:2. The item has a 1:2 aspect ratio, and
    /// the rest of the item is filled with a backdrop.
    PillarBoxed,
}

/// `DeskBarVisibility`. The values are persisted to logs and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeskBarVisibility {
    /// Desk bar is shown in the first overview frame.
    ShownImmediately = 0,
    /// Desk bar is shown after the first overview frame.
    ShownAfterFirstFrame = 1,
    /// Desk bar was never shown during the overview session.
    NotShown = 2,
}

impl DeskBarVisibility {
    /// `DeskBarVisibility::kMaxValue`.
    pub const MAX_VALUE: DeskBarVisibility = DeskBarVisibility::NotShown;
}
