// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/screenshot_area/screenshot_area.{h,cc}`.
//!
//! `aura::Window` is not in any crate. The window is the type parameter `W`,
//! and the area keeps a borrow of it, as the C++ class keeps a raw pointer that
//! it does not own.

use ui_gfx_s2::geometry::rect::Rect;

/// `ScreenshotType`: the type of the screenshot mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenshotType {
    AllRootWindows,
    PartialWindow,
    Window,
}

/// `ScreenshotArea`: the area of a screenshot. For `Window` screenshots `window`
/// is set. For `PartialWindow` screenshots `rect` and `window` are set.
pub struct ScreenshotArea<'a, W: ?Sized> {
    /// The type of the screenshot.
    pub screenshot_type: ScreenshotType,
    /// The window, which is `None` for the screenshots of all root windows.
    pub window: Option<&'a W>,
    /// The rectangle of a partial window screenshot.
    pub rect: Option<Rect>,
}

impl<W: ?Sized> Clone for ScreenshotArea<'_, W> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<W: ?Sized> Copy for ScreenshotArea<'_, W> {}

impl<'a, W: ?Sized> ScreenshotArea<'a, W> {
    /// `ScreenshotArea::CreateForAllRootWindows()`.
    pub fn create_for_all_root_windows() -> Self {
        Self {
            screenshot_type: ScreenshotType::AllRootWindows,
            window: None,
            rect: None,
        }
    }

    /// `ScreenshotArea::CreateForWindow(window)`.
    pub fn create_for_window(window: &'a W) -> Self {
        Self {
            screenshot_type: ScreenshotType::Window,
            window: Some(window),
            rect: None,
        }
    }

    /// `ScreenshotArea::CreateForPartialWindow(window, rect)`.
    pub fn create_for_partial_window(window: &'a W, rect: Rect) -> Self {
        Self {
            screenshot_type: ScreenshotType::PartialWindow,
            window: Some(window),
            rect: Some(rect),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeWindow;

    #[test]
    fn all_root_windows_has_no_window_or_rect() {
        let area: ScreenshotArea<'_, FakeWindow> = ScreenshotArea::create_for_all_root_windows();
        assert_eq!(area.screenshot_type, ScreenshotType::AllRootWindows);
        assert!(area.window.is_none());
        assert!(area.rect.is_none());
    }

    #[test]
    fn window_keeps_the_window() {
        let window = FakeWindow;
        let area = ScreenshotArea::create_for_window(&window);
        assert_eq!(area.screenshot_type, ScreenshotType::Window);
        assert!(std::ptr::eq(area.window.unwrap_or(&FakeWindow), &window));
        assert!(area.rect.is_none());
    }

    #[test]
    fn partial_window_keeps_the_window_and_rect() {
        let window = FakeWindow;
        let rect = Rect::from_xywh(1, 2, 3, 4);
        let area = ScreenshotArea::create_for_partial_window(&window, rect);
        assert_eq!(area.screenshot_type, ScreenshotType::PartialWindow);
        assert!(std::ptr::eq(area.window.unwrap_or(&FakeWindow), &window));
        assert_eq!(area.rect, Some(rect));
        let copy = area;
        assert_eq!(copy.screenshot_type, area.screenshot_type);
        assert_eq!(copy.rect, area.rect);
    }
}
