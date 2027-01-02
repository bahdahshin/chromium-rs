// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/arc/arc_app_icon_descriptor.{h,cc}`.

use ui_gfx_s1::resource_scale_factor::{get_scale_for_resource_scale_factor, ResourceScaleFactor};

/// The size and scale of an ARC app icon. The file names of the icon on disk
/// are derived from them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArcAppIconDescriptor {
    /// The size in density-independent pixels.
    pub dip_size: i32,
    /// The scale factor of the icon.
    pub scale_factor: ResourceScaleFactor,
}

/// `GetScalePercent`: the scale in percent, rounded like `roundf`.
fn get_scale_percent(scale_factor: ResourceScaleFactor) -> i32 {
    (100.0f32 * get_scale_for_resource_scale_factor(scale_factor)).round() as i32
}

impl ArcAppIconDescriptor {
    /// `ArcAppIconDescriptor(dip_size, scale_factor)`.
    ///
    /// # Panics
    ///
    /// Panics unless `dip_size` is positive and `scale_factor` is a scaled
    /// factor (`K100Percent` to `K300Percent`). The C++ `CHECK`s do the same.
    pub fn new(dip_size: i32, scale_factor: ResourceScaleFactor) -> Self {
        assert!(dip_size > 0, "CHECK_GT(dip_size, 0)");
        assert!(
            scale_factor > ResourceScaleFactor::ScaleFactorNone,
            "CHECK_GT(scale_factor, kScaleFactorNone)"
        );
        assert!(
            scale_factor <= ResourceScaleFactor::K300Percent,
            "CHECK_LE(scale_factor, k300Percent)"
        );
        Self {
            dip_size,
            scale_factor,
        }
    }

    /// `GetSizeInPixels()`: the raw icon size in pixels.
    pub fn get_size_in_pixels(&self) -> i32 {
        (self.dip_size as f32 * get_scale_for_resource_scale_factor(self.scale_factor)).round()
            as i32
    }

    /// `GetName()`: the file name of the icon, such as `icon_200p_48.png`.
    pub fn get_name(&self) -> String {
        format!(
            "icon_{}p_{}.png",
            get_scale_percent(self.scale_factor),
            self.dip_size
        )
    }

    /// `GetForegroundIconName()`.
    pub fn get_foreground_icon_name(&self) -> String {
        format!(
            "foreground_icon_{}p_{}.png",
            get_scale_percent(self.scale_factor),
            self.dip_size
        )
    }

    /// `GetBackgroundIconName()`.
    pub fn get_background_icon_name(&self) -> String {
        format!(
            "background_icon_{}p_{}.png",
            get_scale_percent(self.scale_factor),
            self.dip_size
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_use_scale_percent_and_dip_size() {
        let icon = ArcAppIconDescriptor::new(48, ResourceScaleFactor::K200Percent);
        assert_eq!(icon.get_name(), "icon_200p_48.png");
        assert_eq!(
            icon.get_foreground_icon_name(),
            "foreground_icon_200p_48.png"
        );
        assert_eq!(
            icon.get_background_icon_name(),
            "background_icon_200p_48.png"
        );
    }

    #[test]
    fn size_in_pixels_is_scaled_and_rounded() {
        let icon = ArcAppIconDescriptor::new(48, ResourceScaleFactor::K300Percent);
        assert_eq!(icon.get_size_in_pixels(), 144);
        let icon = ArcAppIconDescriptor::new(5, ResourceScaleFactor::K100Percent);
        assert_eq!(icon.get_size_in_pixels(), 5);
    }

    #[test]
    fn order_compares_size_then_scale() {
        let small = ArcAppIconDescriptor::new(16, ResourceScaleFactor::K300Percent);
        let large = ArcAppIconDescriptor::new(32, ResourceScaleFactor::K100Percent);
        assert!(small < large);
        assert_eq!(small, small);
    }

    #[test]
    #[should_panic]
    fn zero_size_is_rejected() {
        let _ = ArcAppIconDescriptor::new(0, ResourceScaleFactor::K100Percent);
    }

    #[test]
    #[should_panic]
    fn unscaled_factor_is_rejected() {
        let _ = ArcAppIconDescriptor::new(16, ResourceScaleFactor::ScaleFactorNone);
    }
}
