// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/input_overlay/constants.h`: the names,
//! sizes and enumerations of the Arc input overlay.

/// About Json strings.
pub const MOUSE_ACTION: &str = "mouse_action";
pub const PRIMARY_CLICK: &str = "primary_click";
pub const SECONDARY_CLICK: &str = "secondary_click";
pub const HOVER_MOVE: &str = "hover_move";
pub const PRIMARY_DRAG_MOVE: &str = "primary_drag_move";
pub const SECONDARY_DRAG_MOVE: &str = "secondary_drag_move";

/// System version for AlphaV2+.
pub const SYSTEM_VERSION_ALPHA_V2_PLUS: &str = "0.2";

/// The coordinates number, including Axis x and y.
pub const AXIS_SIZE: usize = 2;

/// Total key size for ActionMoveKey.
pub const ACTION_MOVE_KEYS_SIZE: usize = 4;

/// Maximum of actions size.
pub const MAX_ACTION_COUNT: usize = 50;

/// The text that is shown for an unknown binding, as UTF-16 code units. The
/// array ends with the terminating zero of the C++ string.
pub const UNKNOWN_BIND: [u16; 2] = [0x003F, 0x0000];

/// The four directions of an action move, as `[x, y]` steps.
pub const DIRECTION: [[i32; AXIS_SIZE]; 4] = [[0, -1], [-1, 0], [0, 1], [1, 0]];

// From ActionTap AlphaV2 design. There is the label offset to touch point in
// the edit mode.
//
// 2 - 3(kDotOutsideStrokeThickness)
pub const OFFSET_TO_TOUCH_POINT: i32 = -1;

/// The space between EditingList and main window when EditingList is outside
/// of the game window.
pub const EDITING_LIST_SPACE_BETWEEN_MAIN_WINDOW: i32 = 5;
/// The offset from the game window content when EditingList is inside of the
/// game window.
pub const EDITING_LIST_OFFSET_INSIDE_MAIN_WINDOW: i32 = 24;
/// The offset from the action view list item to the editing list border.
pub const EDITING_LIST_INSIDE_BORDER_INSETS: i32 = 16;

/// Width of `EditingList`.
pub const EDITING_LIST_WIDTH: i32 = 296;
pub const EDITING_LIST_CORNER_RADIUS: i32 = 24;
/// Width of `ButtonOptionsMenu` minus the triangle height.
pub const BUTTON_OPTIONS_MENU_WIDTH: i32 = 296;

/// Horizontal border inset for `ButtonOptionsMenu` and its children.
pub const BUTTON_OPTIONS_MENU_HORIZONTAL_BORDER_INSET: i32 = 16;

/// Arrow key move distance per key press event.
pub const ARROW_KEY_MOVE_DISTANCE: i32 = 2;

/// Display mode for display overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayMode {
    None,
    /// Display overlay can't receive any events. It shows input mappings as in
    /// view mode and menu anchor.
    View,
    /// Display overlay can receive events and action labels can be focused. It
    /// shows input mapping in edit mode.
    Edit,
}

/// Binding options for different ui display stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingOption {
    /// Current input binding in active.
    Current,
    /// Original default input binding provided by Google.
    Original,
    /// Pending input binding generated during the binding editing before it is
    /// saved.
    Pending,
}

/// Message types for UI displaying different types of messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageType {
    /// `Info` is the type for info message.
    Info,
    /// `Error` is the type for error message.
    Error,
    /// `InfoLabelFocus` is the type for info message when the `ActionLabel` is
    /// focused.
    InfoLabelFocus,
}

/// Position type enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionType {
    /// Default position type.
    Default = 0,
    /// Dependent position type which x or y value depend on the other one.
    Dependent = 1,
}

/// The label position related to touch center for ActionTap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapLabelPosition {
    /// Top-left of touch point. Starts to use in AlphaV2.
    TopLeft = 0,
    /// Top-right of touch point. Starts to use in AlphaV2.
    TopRight = 1,
    /// Bottom-left of touch point. Starts to use in Alpha.
    BottomLeft = 2,
    /// Bottom-right of touch point. Starts to use in Alpha.
    BottomRight = 3,
    /// Undefined label position. Starts to use in AlphaV2.
    None = 4,
}

/// The UI state related to user operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiState {
    /// UI is not hovered or dragged.
    Default = 0,
    /// UI is under dragging.
    Drag = 1,
    /// UI is mouse hovered.
    Hover = 2,
}

/// How the reposition is achieved, for the metrics record. These values are
/// persisted to logs. Entries should not be renumbered and numeric values
/// should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepositionType {
    TouchscreenDragRepostion = 0,
    MouseDragRepostion = 1,
    KeyboardArrowKeyReposition = 2,
}

impl RepositionType {
    /// `kMaxValue` of the C++ enum.
    pub const MAX_VALUE: RepositionType = RepositionType::KeyboardArrowKeyReposition;
}

/// The window state types when recording metrics data for user UI reposition.
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputOverlayWindowStateType {
    Invalid = 0,
    Normal = 1,
    Maximized = 2,
    Fullscreen = 3,
    Snapped = 4,
}

impl InputOverlayWindowStateType {
    /// `kMaxValue` of the C++ enum.
    pub const MAX_VALUE: InputOverlayWindowStateType = InputOverlayWindowStateType::Snapped;
}

/// The four directions of the ActionMove. The values are indexes into
/// [`DIRECTION`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up = 0,
    Left = 1,
    Down = 2,
    Right = 3,
}

impl Direction {
    /// `kMaxValue` of the C++ enum.
    pub const MAX_VALUE: Direction = Direction::Right;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_names_and_sizes() {
        assert_eq!(MOUSE_ACTION, "mouse_action");
        assert_eq!(SECONDARY_DRAG_MOVE, "secondary_drag_move");
        assert_eq!(SYSTEM_VERSION_ALPHA_V2_PLUS, "0.2");
        assert_eq!(AXIS_SIZE, 2);
        assert_eq!(ACTION_MOVE_KEYS_SIZE, 4);
        assert_eq!(MAX_ACTION_COUNT, 50);
    }

    #[test]
    fn unknown_bind_is_a_question_mark_with_terminator() {
        assert_eq!(UNKNOWN_BIND, [u16::from(b'?'), 0]);
    }

    #[test]
    fn directions_match_the_enum_order() {
        assert_eq!(DIRECTION.len(), 4);
        assert_eq!(DIRECTION.first(), Some(&[0, -1]));
        assert_eq!(DIRECTION.get(Direction::Left as usize), Some(&[-1, 0]));
        assert_eq!(DIRECTION.get(Direction::Down as usize), Some(&[0, 1]));
        assert_eq!(DIRECTION.get(Direction::Right as usize), Some(&[1, 0]));
        assert_eq!(Direction::MAX_VALUE, Direction::Right);
    }

    #[test]
    fn layout_values() {
        assert_eq!(OFFSET_TO_TOUCH_POINT, -1);
        assert_eq!(EDITING_LIST_WIDTH, 296);
        assert_eq!(EDITING_LIST_CORNER_RADIUS, 24);
        assert_eq!(BUTTON_OPTIONS_MENU_WIDTH, 296);
        assert_eq!(BUTTON_OPTIONS_MENU_HORIZONTAL_BORDER_INSET, 16);
        assert_eq!(ARROW_KEY_MOVE_DISTANCE, 2);
    }

    #[test]
    fn metric_enums_have_their_max_values() {
        assert_eq!(RepositionType::MAX_VALUE as i32, 2);
        assert_eq!(InputOverlayWindowStateType::MAX_VALUE as i32, 4);
        assert_eq!(PositionType::Dependent as i32, 1);
        assert_eq!(TapLabelPosition::None as i32, 4);
        assert_eq!(UiState::Hover as i32, 2);
    }
}
