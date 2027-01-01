// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/frame/opaque_browser_frame_view_layout_delegate.{h,cc}`.
//!
//! The C++ is a pure interface. The default `GetFrameButtonStyle()` is the one
//! function with a body, and it is a provided method here.

use ui_gfx_s1::geometry::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `OpaqueBrowserFrameViewLayoutDelegate::FrameButtonStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrameButtonStyle {
    /// MD-styled button with a vector image, of class FrameCaptionButton.
    MdButton,
    /// Regular old ImageButton.
    ImageButton,
}

/// `OpaqueBrowserFrameViewLayoutDelegate`.
pub trait OpaqueBrowserFrameViewLayoutDelegate {
    /// Controls the visual placement of the window icon/title in non-tabstrip
    /// mode.
    fn should_show_window_icon(&self) -> bool;
    fn should_show_window_title(&self) -> bool;
    fn get_window_title(&self) -> Vec<u16>;

    /// The size of the window icon. It can differ by platform, because of
    /// fonts.
    fn get_icon_size(&self) -> i32;

    /// The browser's minimum view size. Used to calculate the minimum size of
    /// the whole non-client area.
    fn get_browser_view_minimum_size(&self) -> Size;

    /// Whether to show the (minimize, maximize, close) buttons.
    fn should_show_caption_buttons(&self) -> bool;

    /// True in guest mode or in a non off-the-record session.
    fn is_regular_or_guest_session(&self) -> bool;

    fn can_maximize(&self) -> bool;
    fn can_minimize(&self) -> bool;
    fn is_maximized(&self) -> bool;
    fn is_minimized(&self) -> bool;
    fn is_fullscreen(&self) -> bool;
    fn get_unframed_mode_enabled(&self) -> bool;
    fn is_tab_strip_visible(&self) -> bool;
    fn is_toolbar_visible(&self) -> bool;

    /// The height of the top area of the frame.
    fn get_top_area_height(&self) -> i32;

    /// True if Chrome renders the window frame.
    fn use_custom_frame(&self) -> bool;

    /// True if the top frame is condensed vertically, as when maximized: the
    /// top frame is then only the height of a tab.
    fn is_frame_condensed(&self) -> bool;

    /// The type of the frame buttons.
    fn get_frame_button_style(&self) -> FrameButtonStyle {
        FrameButtonStyle::ImageButton
    }

    fn update_window_controls_overlay(&mut self, bounding_rect: &Rect);

    /// True if a client-side shadow is drawn for restored windows.
    fn should_draw_restored_frame_shadow(&self) -> bool;

    /// Whether the window is in a tiled state. Only Linux has this method.
    #[cfg(target_os = "linux")]
    fn is_tiled(&self) -> bool;

    /// The preferred height of the buttons of the web app frame toolbar. It is
    /// 0 when the toolbar is not visible.
    fn web_app_button_height(&self) -> i32;
}
