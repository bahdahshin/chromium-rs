// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Enums of the accessibility controller, `ash/public/cpp/accessibility_controller_enums.h`.
//! The values of the enums that are recorded in histograms are the same as in C++.

/// An alert that the accessibility controller announces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccessibilityAlert {
    /// Default value, indicates no accessibility alert.
    None,
    /// When caps lock is turned on.
    CapsOn,
    /// When caps lock is turned off.
    CapsOff,
    /// When screen is turned on by tablet power button.
    ScreenOn,
    /// When screen is turned off by tablet power button.
    ScreenOff,
    /// When window moved to another display by accelerators.
    WindowMovedToAnotherDisplay,
    /// When the user attempts a keyboard command that requires a window to work,
    /// and none is available.
    WindowNeeded,
    /// When the user enters window overview mode.
    WindowOverviewModeEntered,
    /// When workspace state just changed to WorkspaceWindowState::kFullscreen.
    WorkspaceFullscreenStateEntered,
    /// When workspace state just changed from WorkspaceWindowState::kFullscreen
    /// to others.
    WorkspaceFullscreenStateExited,
    /// When the user enters saved desks mode.
    SavedDesksModeEntered,
    /// When the user enters faster split screen setup session.
    FasterSplitScreenSetup,
    /// When the user resizes a snap group via arrow keys.
    SnapGroupResizeLeft,
    SnapGroupResizeRight,
    SnapGroupResizeUp,
    SnapGroupResizeDown,
    /// When the user creates a snap group.
    SnapGroupCreation,
}

/// The state of the accessibility panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccessibilityPanelState {
    /// Window bounds are set explicitly.
    Bounded,
    /// Width of panel matches screen width, y_coord and height are set by bounds.
    FullWidth,
    /// Panel occupies the full screen. Bounds are ignored.
    Fullscreen,
}

/// The source that toggled dictation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictationToggleSource {
    /// Toggled by the keyboard command (Search + D).
    Keyboard,
    /// Toggled by the dictation button in the tray.
    Button,
    /// Switch Access context menu button.
    SwitchAccess,
    /// Chromevox chrome extension.
    Chromevox,
    /// Accessibility Common chrome extension.
    AccessibilityCommon,
}

impl DictationToggleSource {
    /// The largest value of the enum.
    pub const MAX_VALUE: Self = Self::AccessibilityCommon;
}

/// The state of Select to Speak.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SelectToSpeakState {
    /// Select to Speak is not actively selecting text or speaking.
    Inactive,
    /// Select to Speak is being used to actively select a new region. Note that
    /// it might also be speaking, but the selecting state takes precedence.
    Selecting,
    /// Select to Speak is currently speaking.
    Speaking,
}

/// An action of the Select to Speak panel. The values are recorded in histograms.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SelectToSpeakPanelAction {
    /// No action.
    None = 0,
    /// Navigate to previous paragraph/block.
    PreviousParagraph = 1,
    /// Navigate to previous sentence.
    PreviousSentence = 2,
    /// Pause text-to-speech.
    Pause = 3,
    /// Resumes text-to-speech.
    Resume = 4,
    /// Navigate to next sentence.
    NextSentence = 5,
    /// Navigate to next paragraph/block.
    NextParagraph = 6,
    /// Exit Select-to-speak.
    Exit = 7,
    /// Change reading speed.
    ChangeSpeed = 8,
}

impl SelectToSpeakPanelAction {
    /// The largest value of the enum.
    pub const MAX_VALUE: Self = Self::ChangeSpeed;
}

/// A command of Switch Access.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SwitchAccessCommand {
    /// Do not perform a command.
    None,
    /// Command to select the focused element.
    Select,
    /// Command to move focus to the next element.
    Next,
    /// Command to move focus to the previous element.
    Previous,
}

/// A command that moves the magnifier viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MagnifierCommand {
    /// Stop moving magnifier viewport.
    MoveStop,
    /// Command to move magnifier viewport up.
    MoveUp,
    /// Command to move magnifier viewport down.
    MoveDown,
    /// Command to move magnifier viewport left.
    MoveLeft,
    /// Command to move magnifier viewport right.
    MoveRight,
}

/// The event that Autoclick performs. The values are recorded in histograms.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AutoclickEventType {
    /// Perform a left click.
    LeftClick = 0,
    /// Perform a right click.
    RightClick = 1,
    /// Perform a drag and drop, i.e. click down at the first dwell, and up at the
    /// second dwell.
    DragAndDrop = 2,
    /// Perform a double-click.
    DoubleClick = 3,
    /// A non-action, i.e. nothing will happen at the end of the dwell time.
    NoAction = 4,
    /// A mousewheel scroll action. An additional menu will be shown for the user
    /// to pick whether they want to scroll up/down/left/right.
    Scroll = 5,
}

impl AutoclickEventType {
    /// The largest value of the enum.
    pub const MAX_VALUE: Self = Self::Scroll;
}

/// The position of the floating accessibility menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloatingMenuPosition {
    /// The bottom right of the screen.
    BottomRight,
    /// The bottom left of the screen.
    BottomLeft,
    /// The top left of the screen.
    TopLeft,
    /// The top right of the screen.
    TopRight,
    /// The default position. This will be either the bottom right in LTR languages
    /// or the bottom right in RTL languages. Once the user explicitly picks
    /// a position it will no longer change with language direction.
    SystemDefault,
}

/// The magnifier following mode. The values are recorded in histograms.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MagnifierMouseFollowingMode {
    /// Continuous following mode.
    Continuous = 0,
    /// Centered following mode.
    Centered = 1,
    /// Edge following mode.
    Edge = 2,
}

impl MagnifierMouseFollowingMode {
    /// The largest value of the enum.
    pub const MAX_VALUE: Self = Self::Edge;
}

/// The icon of the dictation bubble.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictationBubbleIconType {
    Hidden,
    Standby,
    MacroSuccess,
    MacroFail,
}

/// The hint that the dictation bubble shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictationBubbleHintType {
    TrySaying,
    Type,
    Delete,
    SelectAll,
    Undo,
    Help,
    Unselect,
    Copy,
}

/// A notification about the dictation language packs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictationNotificationType {
    AllDlcsDownloaded,
    NoDlcsDownloaded,
    OnlySodaDownloaded,
    OnlyPumpkinDownloaded,
}

/// A notification about the FaceGaze language pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaceGazeNotificationType {
    DlcFailed,
    DlcSucceeded,
}

/// A toast of the accessibility features.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccessibilityToastType {
    DictationMicMuted,
    DictationNoFocusedTextField,
    TouchpadDisabled,
}

/// The dominant hand for Mouse Keys. The values are recorded in histograms.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseKeysDominantHand {
    RightHandDominant = 0,
    LeftHandDominant = 1,
}

impl MouseKeysDominantHand {
    /// The largest value of the enum.
    pub const MAX_VALUE: Self = Self::LeftHandDominant;
}

/// The icon of the Mouse Keys bubble.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseKeysBubbleIconType {
    Hidden,
    ButtonChanged,
    MouseDrag,
}

/// A scroll direction of an accessibility action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccessibilityScrollDirection {
    Up,
    Down,
    Left,
    Right,
}

/// When the touchpad is disabled. The values are recorded in histograms.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisableTouchpadMode {
    Never = 0,
    Always = 1,
    OnExternalMouseConnected = 2,
}

impl DisableTouchpadMode {
    /// The largest value of the enum.
    pub const MAX_VALUE: Self = Self::OnExternalMouseConnected;
}

/// The font style of Hover Text. The values are recorded in histograms.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HoverTextFontStyle {
    SystemSans = 0,
    Serif = 1,
    Monospace = 2,
}

impl HoverTextFontStyle {
    /// The largest value of the enum.
    pub const MAX_VALUE: Self = Self::Monospace;
}

/// The pointer that Hover Text uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HoverTextPointerType {
    Mouse,
    TouchPress,
    TouchRelease,
}
