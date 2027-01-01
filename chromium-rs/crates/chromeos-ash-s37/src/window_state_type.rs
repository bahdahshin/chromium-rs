// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ui/base/window_state_type.h` and `.cc`.
//!
//! `ui::mojom::WindowShowState` is generated from `ui/base/mojom/window_show_state.mojom`,
//! which `chromium-mojom` does not generate. Its six values are written here,
//! with the `kEnd` marker.

#![allow(non_camel_case_types)]

/// `ui::mojom::WindowShowState`, from `ui/base/mojom/window_show_state.mojom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WindowShowState {
    #[default]
    kDefault = 0,
    kNormal = 1,
    kMinimized = 2,
    kMaximized = 3,
    /// Views only, not persisted.
    kInactive = 4,
    kFullscreen = 5,
    /// The end marker of the enum, which is not a window state.
    kEnd = 6,
}

/// `chromeos::WindowStateType`: a superset of `ui::mojom::WindowShowState`.
/// Ash has more states than the general enum, and these need to be communicated
/// back to Chrome. The values are kept in sync with `WindowStateType` in
/// `tools/metrics/histograms/enums.xml`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WindowStateType {
    // States which correspond to ui.mojom.ShowState.
    #[default]
    kDefault,
    kNormal,
    kMinimized,
    kMaximized,
    kInactive,
    kFullscreen,
    // Additional ash states.
    kPrimarySnapped,
    kSecondarySnapped,
    /// A window is pinned on top of other windows with fullscreenized.
    /// Corresponding shelf should be hidden, also most of windows other than the
    /// pinned one should be hidden.
    kPinned,
    kTrustedPinned,
    /// A window in Picture-in-Picture mode (PIP).
    kPip,
    /// A window is floated on top of other windows (except PIP). When a window is
    /// floated, users are allowed to change the position and size of the window.
    /// One floated window is allowed per desk.
    kFloated,
}

impl WindowStateType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::kFloated;
}

/// `operator<<(std::ostream&, WindowStateType)`: the name of the enum value.
pub fn window_state_type_to_string(state: WindowStateType) -> &'static str {
    match state {
        WindowStateType::kDefault => "kDefault",
        WindowStateType::kNormal => "kNormal",
        WindowStateType::kMinimized => "kMinimized",
        WindowStateType::kMaximized => "kMaximized",
        WindowStateType::kInactive => "kInactive",
        WindowStateType::kFullscreen => "kFullscreen",
        WindowStateType::kPrimarySnapped => "kPrimarySnapped",
        WindowStateType::kSecondarySnapped => "kSecondarySnapped",
        WindowStateType::kPinned => "kPinned",
        WindowStateType::kTrustedPinned => "kTrustedPinned",
        WindowStateType::kPip => "kPip",
        WindowStateType::kFloated => "kFloated",
    }
}

/// `ToWindowStateType`. Note: LEFT/RIGHT MAXIMIZED, AUTO_POSITIONED types are lost
/// when converting to `ui::mojom::WindowShowState`.
///
/// # Panics
///
/// Panics for `kEnd`, which is not a window state (the C++ has `NOTREACHED()`).
pub fn to_window_state_type(state: WindowShowState) -> WindowStateType {
    match state {
        WindowShowState::kDefault => WindowStateType::kDefault,
        WindowShowState::kNormal => WindowStateType::kNormal,
        WindowShowState::kMinimized => WindowStateType::kMinimized,
        WindowShowState::kMaximized => WindowStateType::kMaximized,
        WindowShowState::kInactive => WindowStateType::kInactive,
        WindowShowState::kFullscreen => WindowStateType::kFullscreen,
        WindowShowState::kEnd => panic!("kEnd is not a window show state"),
    }
}

/// `ToWindowShowState`. Note: LEFT/RIGHT MAXIMIZED, AUTO_POSITIONED types are lost
/// when converting to `ui::mojom::WindowShowState`.
pub fn to_window_show_state(state_type: WindowStateType) -> WindowShowState {
    match state_type {
        WindowStateType::kDefault => WindowShowState::kDefault,
        WindowStateType::kNormal
        | WindowStateType::kSecondarySnapped
        | WindowStateType::kPrimarySnapped
        | WindowStateType::kPip
        | WindowStateType::kFloated => WindowShowState::kNormal,

        WindowStateType::kMinimized => WindowShowState::kMinimized,
        WindowStateType::kMaximized => WindowShowState::kMaximized,
        WindowStateType::kInactive => WindowShowState::kInactive,
        WindowStateType::kFullscreen
        | WindowStateType::kPinned
        | WindowStateType::kTrustedPinned => WindowShowState::kFullscreen,
    }
}

/// Returns true if `state_type` is PINNED or TRUSTED_PINNED.
pub fn is_pinned_window_state_type(state_type: WindowStateType) -> bool {
    state_type == WindowStateType::kPinned || state_type == WindowStateType::kTrustedPinned
}

/// Returns true if `state_type` is FULLSCREEN, PINNED, or TRUSTED_PINNED.
pub fn is_fullscreen_or_pinned_window_state_type(state_type: WindowStateType) -> bool {
    state_type == WindowStateType::kFullscreen || is_pinned_window_state_type(state_type)
}

/// Returns true if `state_type` is MAXIMIZED, FULLSCREEN, PINNED, or TRUSTED_PINNED.
pub fn is_maximized_or_fullscreen_or_pinned_window_state_type(state_type: WindowStateType) -> bool {
    state_type == WindowStateType::kMaximized
        || is_fullscreen_or_pinned_window_state_type(state_type)
}

/// Returns true if `state_type` is MAXIMIZED or FULLSCREEN.
pub fn is_maximized_or_fullscreen_window_state_type(state_type: WindowStateType) -> bool {
    state_type == WindowStateType::kMaximized || state_type == WindowStateType::kFullscreen
}

/// Returns true if `state_type` is MINIMIZED.
pub fn is_minimized_window_state_type(state_type: WindowStateType) -> bool {
    state_type == WindowStateType::kMinimized
}

/// Returns true if `state_type` is either NORMAL or DEFAULT.
pub fn is_normal_window_state_type(state_type: WindowStateType) -> bool {
    state_type == WindowStateType::kNormal || state_type == WindowStateType::kDefault
}

/// Returns true if `state_type` is either PRIMARY_SNAPPED or SECONDARY_SNAPPED.
pub fn is_snapped_window_state_type(state_type: WindowStateType) -> bool {
    state_type == WindowStateType::kPrimarySnapped
        || state_type == WindowStateType::kSecondarySnapped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_window_state_type_maps_each_show_state() {
        assert_eq!(
            to_window_state_type(WindowShowState::kDefault),
            WindowStateType::kDefault
        );
        assert_eq!(
            to_window_state_type(WindowShowState::kNormal),
            WindowStateType::kNormal
        );
        assert_eq!(
            to_window_state_type(WindowShowState::kMinimized),
            WindowStateType::kMinimized
        );
        assert_eq!(
            to_window_state_type(WindowShowState::kMaximized),
            WindowStateType::kMaximized
        );
        assert_eq!(
            to_window_state_type(WindowShowState::kInactive),
            WindowStateType::kInactive
        );
        assert_eq!(
            to_window_state_type(WindowShowState::kFullscreen),
            WindowStateType::kFullscreen
        );
    }

    #[test]
    #[should_panic(expected = "kEnd is not a window show state")]
    fn to_window_state_type_of_end_panics() {
        let _ = to_window_state_type(WindowShowState::kEnd);
    }

    #[test]
    fn to_window_show_state_maps_ash_states_to_show_states() {
        assert_eq!(
            to_window_show_state(WindowStateType::kPrimarySnapped),
            WindowShowState::kNormal
        );
        assert_eq!(
            to_window_show_state(WindowStateType::kSecondarySnapped),
            WindowShowState::kNormal
        );
        assert_eq!(
            to_window_show_state(WindowStateType::kPip),
            WindowShowState::kNormal
        );
        assert_eq!(
            to_window_show_state(WindowStateType::kFloated),
            WindowShowState::kNormal
        );
        assert_eq!(
            to_window_show_state(WindowStateType::kPinned),
            WindowShowState::kFullscreen
        );
        assert_eq!(
            to_window_show_state(WindowStateType::kTrustedPinned),
            WindowShowState::kFullscreen
        );
        assert_eq!(
            to_window_show_state(WindowStateType::kDefault),
            WindowShowState::kDefault
        );
        assert_eq!(
            to_window_show_state(WindowStateType::kInactive),
            WindowShowState::kInactive
        );
    }

    #[test]
    fn predicates() {
        assert!(is_pinned_window_state_type(WindowStateType::kTrustedPinned));
        assert!(!is_pinned_window_state_type(WindowStateType::kFullscreen));
        assert!(is_fullscreen_or_pinned_window_state_type(
            WindowStateType::kPinned
        ));
        assert!(!is_fullscreen_or_pinned_window_state_type(
            WindowStateType::kMaximized
        ));
        assert!(is_maximized_or_fullscreen_or_pinned_window_state_type(
            WindowStateType::kMaximized
        ));
        assert!(!is_maximized_or_fullscreen_or_pinned_window_state_type(
            WindowStateType::kNormal
        ));
        assert!(is_maximized_or_fullscreen_window_state_type(
            WindowStateType::kFullscreen
        ));
        assert!(!is_maximized_or_fullscreen_window_state_type(
            WindowStateType::kPinned
        ));
        assert!(is_minimized_window_state_type(WindowStateType::kMinimized));
        assert!(is_normal_window_state_type(WindowStateType::kDefault));
        assert!(is_normal_window_state_type(WindowStateType::kNormal));
        assert!(!is_normal_window_state_type(WindowStateType::kPip));
        assert!(is_snapped_window_state_type(
            WindowStateType::kPrimarySnapped
        ));
        assert!(!is_snapped_window_state_type(WindowStateType::kFloated));
    }

    #[test]
    fn names_and_max_value() {
        assert_eq!(
            window_state_type_to_string(WindowStateType::kTrustedPinned),
            "kTrustedPinned"
        );
        assert_eq!(
            window_state_type_to_string(WindowStateType::kFloated),
            "kFloated"
        );
        assert_eq!(WindowStateType::MAX_VALUE, WindowStateType::kFloated);
        assert_eq!(WindowShowState::kEnd as i32, 6);
    }
}
