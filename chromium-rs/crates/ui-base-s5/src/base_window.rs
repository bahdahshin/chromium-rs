// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::BaseWindow`: the interface of a top-level window.

use ui_base_s1::ui_base_types::ZOrderLevel;
use ui_gfx_s2::geometry::rect::Rect;

/// `ui::mojom::WindowShowState`, from `ui/base/mojom/window_show_state.mojom`.
/// The generated code is not in `chromium-mojom`, so the enum is here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowShowState {
    #[default]
    Default = 0,
    Normal = 1,
    Minimized = 2,
    Maximized = 3,
    /// Views only, not persisted.
    Inactive = 4,
    Fullscreen = 5,
    End = 6,
}

/// `ui::BaseWindow`. `NativeWindow` is the platform identifier of the window,
/// `gfx::NativeWindow`.
pub trait BaseWindow {
    /// The platform identifier of the window.
    type NativeWindow;

    /// Returns true if the window is the active and focused window.
    fn is_active(&self) -> bool;

    /// Returns true if the window is maximized (zoomed).
    fn is_maximized(&self) -> bool;

    /// Returns true if the window is minimized.
    fn is_minimized(&self) -> bool;

    /// Returns true if the window is full screen.
    fn is_fullscreen(&self) -> bool;

    /// Returns a platform-dependent identifier for this window.
    fn get_native_window(&self) -> Self::NativeWindow;

    /// Returns the non-maximized bounds of the window, in screen coordinates,
    /// even if the window is maximized or minimized.
    fn get_restored_bounds(&self) -> Rect;

    /// Returns the restore state of the window (platform dependent).
    fn get_restored_state(&self) -> WindowShowState;

    /// Returns the current bounds of the window. They differ from
    /// `get_restored_bounds` only for maximized and minimized windows.
    fn get_bounds(&self) -> Rect;

    /// Shows the window, or activates it if it is already visible.
    fn show(&mut self);

    /// Hides the window.
    fn hide(&mut self);

    /// Returns whether the window is visible.
    fn is_visible(&self) -> bool;

    /// Shows the window without activating it. Does nothing if it is visible.
    fn show_inactive(&mut self);

    /// Closes the window as soon as possible. The close may wait for an
    /// operation in progress, such as a drag.
    fn close(&mut self);

    /// Activates (brings to front) the window, restoring it from minimized if
    /// necessary.
    fn activate(&mut self);

    /// Deactivates the window, so that the next window in Z order becomes the
    /// active one.
    fn deactivate(&mut self);

    /// Returns true if the window is currently in a state where it can be
    /// resized. If it returns true, `result` is set to `Ok`; otherwise `result`
    /// is set to the reason resizing is prohibited.
    ///
    /// Compiled only for Android, like the C++ `BaseWindow::CanResize`, which
    /// sits under `BUILDFLAG(IS_ANDROID)`.
    #[cfg(target_os = "android")]
    fn can_resize(
        &self,
        result: &mut ui_base_s1::ui_base_types::WindowResizePrecheckResult,
    ) -> bool;

    /// Maximizes the window.
    fn maximize(&mut self);

    /// Minimizes the window.
    fn minimize(&mut self);

    /// Restores the window.
    fn restore(&mut self);

    /// Sets the size and position of the window.
    fn set_bounds(&mut self, bounds: Rect);

    /// Flashes the taskbar item of the window if `flash` is true, and stops
    /// flashing if it is false.
    fn flash_frame(&mut self, flash: bool);

    /// Returns the Z-order level of the window.
    fn get_z_order_level(&self) -> ZOrderLevel;

    /// Sets the Z-order level of the window.
    fn set_z_order_level(&mut self, order: ZOrderLevel);
}

/// `BaseWindow::IsRestored`: true if the window is neither maximized, minimized
/// nor full screen.
pub fn is_restored<W: BaseWindow + ?Sized>(window: &W) -> bool {
    !window.is_maximized() && !window.is_minimized() && !window.is_fullscreen()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window with fixed states, for `is_restored`.
    struct FakeWindow {
        maximized: bool,
        minimized: bool,
        fullscreen: bool,
    }

    impl BaseWindow for FakeWindow {
        type NativeWindow = u32;
        fn is_active(&self) -> bool {
            false
        }
        fn is_maximized(&self) -> bool {
            self.maximized
        }
        fn is_minimized(&self) -> bool {
            self.minimized
        }
        fn is_fullscreen(&self) -> bool {
            self.fullscreen
        }
        fn get_native_window(&self) -> u32 {
            0
        }
        fn get_restored_bounds(&self) -> Rect {
            Rect::default()
        }
        fn get_restored_state(&self) -> WindowShowState {
            WindowShowState::Normal
        }
        fn get_bounds(&self) -> Rect {
            Rect::default()
        }
        fn show(&mut self) {}
        fn hide(&mut self) {}
        fn is_visible(&self) -> bool {
            true
        }
        fn show_inactive(&mut self) {}
        fn close(&mut self) {}
        fn activate(&mut self) {}
        fn deactivate(&mut self) {}
        fn maximize(&mut self) {}
        fn minimize(&mut self) {}
        fn restore(&mut self) {}
        fn set_bounds(&mut self, _bounds: Rect) {}
        fn flash_frame(&mut self, _flash: bool) {}
        fn get_z_order_level(&self) -> ZOrderLevel {
            ZOrderLevel::Normal
        }
        fn set_z_order_level(&mut self, _order: ZOrderLevel) {}
    }

    #[test]
    fn is_restored_needs_no_maximized_minimized_or_fullscreen() {
        let window = |maximized, minimized, fullscreen| FakeWindow {
            maximized,
            minimized,
            fullscreen,
        };
        assert!(is_restored(&window(false, false, false)));
        assert!(!is_restored(&window(true, false, false)));
        assert!(!is_restored(&window(false, true, false)));
        assert!(!is_restored(&window(false, false, true)));
    }

    #[test]
    fn window_show_state_values_match_mojom() {
        assert_eq!(WindowShowState::Default as u32, 0);
        assert_eq!(WindowShowState::Fullscreen as u32, 5);
        assert_eq!(WindowShowState::End as u32, 6);
    }
}
