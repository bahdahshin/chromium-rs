// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/linux/nav_button_provider.h`. It is an interface only.

use ui_gfx_s1::geometry::insets::Insets;
use ui_gfx_s1::image_skia::ImageSkia;

/// `ui::NavButtonProvider::FrameButtonDisplayType`. It is similar to
/// `views::FrameButton`, but `kMaximize` and `kRestore` are separate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameButtonDisplayType {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// `ui::NavButtonProvider::ButtonState`, based on `views::Button::ButtonState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonState {
    Normal,
    Hovered,
    Pressed,
    Disabled,
}

/// `ui::NavButtonProvider`.
pub trait NavButtonProvider {
    /// `RedrawImages`: redraws all images and updates the size state.
    /// `top_area_height` is the height available for the buttons, and the
    /// buttons can be drawn larger when more height is available. `active` is
    /// whether the window the buttons reside in is activated.
    fn redraw_images(&mut self, top_area_height: i32, maximized: bool, active: bool);

    /// `GetImage`: the cached button image for `button_type` and `state`.
    fn get_image(&self, button_type: FrameButtonDisplayType, state: ButtonState) -> ImageSkia;

    /// `GetNavButtonMargin`: the external margin around a button. The left
    /// inset is the leading margin, and the right inset is the trailing one.
    fn get_nav_button_margin(&self, button_type: FrameButtonDisplayType) -> Insets;

    /// `GetTopAreaSpacing`: the internal spacing (padding and border) of the
    /// top area. The left inset is the leading spacing, and the right inset is
    /// the trailing one.
    fn get_top_area_spacing(&self) -> Insets;

    /// `GetNavButtonHeight`: the height of the tallest button, with its margins.
    fn get_nav_button_height(&self, maximized: bool) -> i32;

    /// `GetInterNavButtonSpacing`: the spacing between buttons.
    fn get_inter_nav_button_spacing(&self) -> i32;
}
