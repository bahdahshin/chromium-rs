// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::ThemeProvider`: the bitmaps and colour information of a theme.
//!
//! The image methods are the ones of the Linux and ChromeOS builds. The C++
//! class leaves them out on Android, which is not ported.

use std::rc::Rc;

use ui_gfx_s1::image_skia::ImageSkia;
use ui_gfx_s1::resource_scale_factor::ResourceScaleFactor;
use ui_gfx_s6::color_utils::Hsl;

/// `ui::ThemeProvider`. The methods take `&self`, so that an implementation
/// keeps its state behind `RefCell` or similar.
pub trait ThemeProvider {
    /// `GetTint(id)`: the HSL shift that `id` names.
    fn get_tint(&self, id: i32) -> Hsl;

    /// `GetDisplayProperty(id)`: a display property that `id` names, such as an
    /// alignment, a width or a height.
    fn get_display_property(&self, id: i32) -> i32;

    /// `GetImageSkiaNamed(id)`: the image that `id` names, or `None` when the
    /// provider has none.
    fn get_image_skia_named(&self, id: i32) -> Option<&ImageSkia>;

    /// `ShouldUseNativeFrame()`: true to use the native system frame (typically
    /// Aero glass), false for a custom frame.
    fn should_use_native_frame(&self) -> bool;

    /// `HasCustomImage(id)`: true if the provider has the image. The default
    /// theme may not have it, but a custom theme might (badges and the like).
    fn has_custom_image(&self, id: i32) -> bool;

    /// `GetRawData(id, scale_factor)`: the image data of the theme file for
    /// `id`, or `None` on error. Only valid for un-themed resources and the
    /// themed NTP resources in most implementations.
    fn get_raw_data(&self, id: i32, scale_factor: ResourceScaleFactor) -> Option<Rc<[u8]>>;
}
