// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Enums and histogram names of `ash/wm/desks/desks_histogram_enums.h`.

/// `ash::DesksCreationRemovalSource`: what created or removed a desk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DesksCreationRemovalSource {
    Button = 0,
    Keyboard = 1,
    DesksRestore = 2,
    LaunchTemplate = 3,
    DragToNewDeskButton = 4,
    SaveAndRecall = 5,
    Api = 6,
    EnsureDefaultDesk = 7,
    FloatingWorkspace = 8,
    DeskButtonDeskBarButton = 9,
    Coral = 10,
}

impl DesksCreationRemovalSource {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Coral;
}

/// `ash::DesksMoveWindowFromActiveDeskSource`: how a window left the active desk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DesksMoveWindowFromActiveDeskSource {
    DragAndDrop = 0,
    Shortcut = 1,
    SendToDesk = 2,
    VisibleOnAllDesks = 3,
    Coral = 4,
}

impl DesksMoveWindowFromActiveDeskSource {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Coral;
}

/// `ash::DesksSwitchSource`: what switched the active desk.
///
/// The C++ marks some values as deprecated or removed. They are left
/// out, so the numbers 7 are not used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DesksSwitchSource {
    NewDeskShortcut = 0,
    DeskRemoved = 1,
    DeskSwitchShortcut = 2,
    MiniViewButton = 3,
    WindowActivated = 4,
    DeskSwitchTouchpad = 5,
    UserSwitch = 6,
    LaunchTemplate = 8,
    IndexedDeskSwitchShortcut = 9,
    RemovalUndone = 10,
    ApiSwitch = 11,
    ApiLaunch = 12,
    DeskButtonSwitchButton = 13,
    DeskButtonDeskRemoved = 14,
    DeskButtonMiniViewButton = 15,
    DeskRestored = 16,
    Coral = 17,
}

impl DesksSwitchSource {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Coral;
}

pub const NEW_DESK_HISTOGRAM_NAME: &str = "Ash.Desks.NewDesk2";
pub const DESK_SWITCH_HISTOGRAM_NAME: &str = "Ash.Desks.DesksSwitch";
pub const REMOVE_DESK_HISTOGRAM_NAME: &str = "Ash.Desks.RemoveDesk";
pub const NUMBER_OF_CUSTOM_NAMES_HISTOGRAM_NAME: &str = "Ash.Desks.CustomNameCount";
pub const PERCENTAGE_OF_CUSTOM_NAMES_HISTOGRAM_NAME: &str = "Ash.Desks.CustomNamePercentage";
pub const CUSTOM_NAME_CREATED_HISTOGRAM_NAME: &str = "Ash.Desks.CustomNameCreated";
pub const DESK_BUTTON_PRESSES_HISTOGRAM_NAME: &str = "Ash.Desks.DeskButton.Presses";
pub const DESK_BUTTON_DESK_BAR_ACTIVATE_DESK_HISTOGRAM_NAME: &str =
    "Ash.Desks.DeskButton.BarAction.ActivateDesk";
pub const DESK_BUTTON_DESK_BAR_CLOSE_DESK_HISTOGRAM_NAME: &str =
    "Ash.Desks.DeskButton.BarAction.CloseDesk";
pub const DESK_BUTTON_DESK_BAR_COMBINE_DESKS_HISTOGRAM_NAME: &str =
    "Ash.Desks.DeskButton.BarAction.CombineDesks";
pub const DESK_BUTTON_DESK_BAR_NEW_DESK_HISTOGRAM_NAME: &str =
    "Ash.Desks.DeskButton.BarAction.NewDesk";
pub const DESK_BUTTON_DESK_BAR_OPEN_CONTEXT_MENU_HISTOGRAM_NAME: &str =
    "Ash.Desks.DeskButton.BarAction.OpenContextMenu";
pub const DESK_BUTTON_DESK_BAR_OPEN_LIBRARY_HISTOGRAM_NAME: &str =
    "Ash.Desks.DeskButton.BarAction.OpenLibrary";
pub const DESK_BUTTON_DESK_BAR_RENAME_DESK_HISTOGRAM_NAME: &str =
    "Ash.Desks.DeskButton.BarAction.RenameDesk";
pub const DESK_BUTTON_DESK_BAR_REORDER_DESK_HISTOGRAM_NAME: &str =
    "Ash.Desks.DeskButton.BarAction.ReorderDesk";
pub const OVERVIEW_DESK_BAR_ACTIVATE_DESK_HISTOGRAM_NAME: &str =
    "Ash.Desks.Overview.BarAction.ActivateDesk";
pub const OVERVIEW_DESK_BAR_CLOSE_DESK_HISTOGRAM_NAME: &str =
    "Ash.Desks.Overview.BarAction.CloseDesk";
pub const OVERVIEW_DESK_BAR_COMBINE_DESKS_HISTOGRAM_NAME: &str =
    "Ash.Desks.Overview.BarAction.CombineDesks";
pub const OVERVIEW_DESK_BAR_NEW_DESK_HISTOGRAM_NAME: &str = "Ash.Desks.Overview.BarAction.NewDesk";
pub const OVERVIEW_DESK_BAR_OPEN_CONTEXT_MENU_HISTOGRAM_NAME: &str =
    "Ash.Desks.Overview.BarAction.OpenContextMenu";
pub const OVERVIEW_DESK_BAR_OPEN_LIBRARY_HISTOGRAM_NAME: &str =
    "Ash.Desks.Overview.BarAction.OpenLibrary";
pub const OVERVIEW_DESK_BAR_RENAME_DESK_HISTOGRAM_NAME: &str =
    "Ash.Desks.Overview.BarAction.RenameDesk";
pub const OVERVIEW_DESK_BAR_REORDER_DESK_HISTOGRAM_NAME: &str =
    "Ash.Desks.Overview.BarAction.ReorderDesk";
pub const DESK_SWITCH_SCREENSHOT_RESULT_HISTOGRAM_NAME: &str =
    "Ash.Desks.DesksSwitchScreenshotResult";
