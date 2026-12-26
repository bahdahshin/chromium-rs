// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/ui_base_types.h`: small types that describe windows and
//! buttons.
//!
//! The header has no functions. Its types are ported with all of their values,
//! including the Android and Linux-only ones, so that every build of the
//! header is represented.

/// `ui::WindowTiledEdges`: which edges of a window are tiled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WindowTiledEdges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

/// `ui::WindowManagerCapabilities` (Linux): the capabilities that the window
/// manager advertises. All of them are true when the compositor does not say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowManagerCapabilities {
    pub window_menu: bool,
    pub maximize: bool,
    pub fullscreen: bool,
    pub minimize: bool,
}

impl Default for WindowManagerCapabilities {
    fn default() -> Self {
        Self {
            window_menu: true,
            maximize: true,
            fullscreen: true,
            minimize: true,
        }
    }
}

/// `ui::ButtonStyle`, from least to most prominent: `Text`, `Default`, `Tonal`,
/// `Prominent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ButtonStyle {
    Text,
    #[default]
    Default,
    Tonal,
    Prominent,
}

/// `ui::ZOrderLevel`: the class and z-order of a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ZOrderLevel {
    /// The default level for windows.
    #[default]
    Normal = 0,
    /// A floating window, above the other normal windows.
    FloatingWindow = 1,
    /// UI elements that annotate positions on the screen.
    FloatingUiElement = 2,
    /// Security UI that must be in front of everything else.
    SecuritySurface = 3,
}

/// `ui::OwnedWindowAnchorPosition`: where an owned window is anchored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OwnedWindowAnchorPosition {
    #[default]
    None,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    BottomLeft,
    TopRight,
    BottomRight,
}

/// `ui::OwnedWindowAnchorGravity`: the direction in which an owned window is
/// placed from its anchor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OwnedWindowAnchorGravity {
    #[default]
    None,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    BottomLeft,
    TopRight,
    BottomRight,
}

/// `ui::OwnedWindowConstraintAdjustment`: how a compositor may move or resize
/// an owned window. A bit set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct OwnedWindowConstraintAdjustment(pub u32);

impl OwnedWindowConstraintAdjustment {
    pub const ADJUSTMENT_NONE: Self = Self(0);
    pub const ADJUSTMENT_SLIDE_X: Self = Self(1 << 0);
    pub const ADJUSTMENT_SLIDE_Y: Self = Self(1 << 1);
    pub const ADJUSTMENT_FLIP_X: Self = Self(1 << 2);
    pub const ADJUSTMENT_FLIP_Y: Self = Self(1 << 3);
    pub const ADJUSTMENT_RESIZE_X: Self = Self(1 << 4);
    /// C++ `kAdjustmentRezizeY`, with the spelling corrected.
    pub const ADJUSTMENT_RESIZE_Y: Self = Self(1 << 5);
}

/// `ui::WindowResizePrecheckResult`. The values are the same on every build.
/// The Android values are listed too, so the enum is complete.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WindowResizePrecheckResult {
    /// The window can be resized.
    #[default]
    Ok = 0,
    /// The window has size controls that prevent a resize.
    HasWindowSizeControls = 1,
    /// Resizing for the Web API is not allowed for this window.
    NotResizableFromWebApi = 2,
    /// The window has a hit-test mask.
    WindowHasHitTestMask = 3,
    /// Android: the app must hold the browser role to change window bounds.
    AndroidBrowserRoleNotHeld = 4,
    /// Android: the API needs a newer SDK.
    AndroidSdkTooLow = 5,
    /// Android: only free-form windows can change bounds.
    AndroidNotAFreeformWindow = 6,
    /// Android: the app task is null.
    AndroidNullAppTask = 7,
    /// Android: the task has no activity.
    AndroidNoActivity = 8,
    /// Android: the `AconfigFlaggedApiDelegate` is null.
    AndroidNullAconfigFlaggedApiDelegate = 9,
}

/// `ui::FrameType`: browser or other window, for frame decoration styling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FrameType {
    Browser,
    #[default]
    Default,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        assert!(!WindowTiledEdges::default().left);
        let caps = WindowManagerCapabilities::default();
        assert!(caps.window_menu && caps.maximize && caps.fullscreen && caps.minimize);
        assert_eq!(ButtonStyle::default(), ButtonStyle::Default);
        assert!(ButtonStyle::Text < ButtonStyle::Prominent);
        assert_eq!(ZOrderLevel::default(), ZOrderLevel::Normal);
        assert!(ZOrderLevel::Normal < ZOrderLevel::SecuritySurface);
        assert_eq!(WindowResizePrecheckResult::Ok as i32, 0);
        assert_eq!(WindowResizePrecheckResult::WindowHasHitTestMask as i32, 3);
        assert_eq!(FrameType::default(), FrameType::Default);
    }

    #[test]
    fn constraint_adjustment_bits() {
        assert_eq!(
            OwnedWindowConstraintAdjustment::ADJUSTMENT_RESIZE_Y.0,
            1 << 5
        );
        assert_eq!(OwnedWindowConstraintAdjustment::ADJUSTMENT_NONE.0, 0);
    }
}
