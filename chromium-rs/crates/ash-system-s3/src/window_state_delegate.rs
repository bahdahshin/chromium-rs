// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/wm/window_state_delegate.{h,cc}`.
//!
//! `ash::WindowState` is not in any crate yet, so the window state is an
//! associated type that the implementation names.

use ui_gfx_s1::geometry::PointF;

/// A delegate that can change how a window behaves. The defaults do nothing,
/// and [`WindowStateDelegate::toggle_fullscreen`] returns false, which tells
/// the caller to use its default.
pub trait WindowStateDelegate {
    /// `ash::WindowState`.
    type WindowState: ?Sized;

    /// Toggles the window into or out of fullscreen. Returns false if the
    /// caller should use the default fullscreen behaviour.
    fn toggle_fullscreen(&mut self, _window_state: &mut Self::WindowState) -> bool {
        false
    }

    /// Toggles the trusted-pinned state, where a window has exclusive control
    /// of the screen.
    fn toggle_trusted_pinned(&mut self, _window_state: &mut Self::WindowState) {}

    /// Called when a drag starts. `component` is a `ui::HitTestCompat` value.
    fn on_drag_started(&mut self, _component: i32) {}

    /// Called when a drag finishes. `cancel` is true if it was canceled.
    fn on_drag_finished(&mut self, _cancel: bool, _location: &PointF) {}

    /// Called when the window is being destroyed.
    fn on_window_destroying(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Window {
        pinned: bool,
    }

    struct DefaultDelegate;

    impl WindowStateDelegate for DefaultDelegate {
        type WindowState = Window;
    }

    #[test]
    fn defaults_do_nothing_and_do_not_toggle_fullscreen() {
        let mut delegate = DefaultDelegate;
        let mut window = Window { pinned: false };
        assert!(!delegate.toggle_fullscreen(&mut window));
        delegate.toggle_trusted_pinned(&mut window);
        assert!(!window.pinned);
        delegate.on_drag_started(1);
        delegate.on_drag_finished(true, &PointF::default());
        delegate.on_window_destroying();
    }
}
