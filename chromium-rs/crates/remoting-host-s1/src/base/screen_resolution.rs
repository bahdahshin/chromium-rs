// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The dimensions and DPI of a screen. Ports `remoting/host/base/screen_resolution.{h,cc}`.

use std::fmt::{self, Display};

use crate::webrtc_types::{DesktopSize, DesktopVector};

/// `ScreenResolution`: a size in pixels and a DPI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenResolution {
    dimensions: DesktopSize,
    dpi: DesktopVector,
}

impl ScreenResolution {
    /// `ScreenResolution(dimensions, dpi)`. The C++ checks that the dimensions
    /// are not negative and the DPI is not negative, with `DCHECK`s.
    pub fn new(dimensions: DesktopSize, dpi: DesktopVector) -> Self {
        debug_assert!(!dimensions.is_empty() || dimensions.equals(&DesktopSize::default()));
        debug_assert!(dpi.x() >= 0);
        debug_assert!(dpi.y() >= 0);
        Self { dimensions, dpi }
    }

    /// Returns the screen dimensions scaled to `new_dpi`, saturated at
    /// `i32::MAX`. An axis whose DPI in `self` is zero gives 0.
    pub fn scale_dimensions_to_dpi(&self, new_dpi: &DesktopVector) -> DesktopSize {
        let width = scale_axis(
            i64::from(self.dimensions.width()),
            i64::from(new_dpi.x()),
            i64::from(self.dpi.x()),
        );
        let height = scale_axis(
            i64::from(self.dimensions.height()),
            i64::from(new_dpi.y()),
            i64::from(self.dpi.y()),
        );
        DesktopSize::new(width, height)
    }

    /// Dimensions of the screen in pixels.
    pub fn dimensions(&self) -> &DesktopSize {
        &self.dimensions
    }

    /// The vertical and horizontal DPI of the screen.
    pub fn dpi(&self) -> &DesktopVector {
        &self.dpi
    }

    /// True if the dimensions are empty or the DPI is zero.
    pub fn is_empty(&self) -> bool {
        self.dimensions.is_empty() || self.dpi.is_zero()
    }

    /// True if the dimensions and the DPI of both match.
    pub fn equals(&self, other: &ScreenResolution) -> bool {
        self.dimensions.equals(&other.dimensions) && self.dpi.equals(&other.dpi)
    }
}

/// One axis of `ScaleDimensionsToDpi`: `size * new_dpi / dpi`, at most
/// `i32::MAX`, narrowed to `i32` as the C++ `DesktopSize` constructor does.
fn scale_axis(size: i64, new_dpi: i64, dpi: i64) -> i32 {
    let scaled = size
        .checked_mul(new_dpi)
        .and_then(|product| product.checked_div(dpi))
        .unwrap_or(0);
    scaled.min(i64::from(i32::MAX)) as i32
}

impl Display for ScreenResolution {
    /// `operator<<`: `WIDTHxHEIGHT @ DPIXxDPIY`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}x{} @ {}x{}",
            self.dimensions.width(),
            self.dimensions.height(),
            self.dpi.x(),
            self.dpi.y()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty() {
        let resolution1 =
            ScreenResolution::new(DesktopSize::new(100, 100), DesktopVector::new(10, 10));
        assert!(!resolution1.is_empty());

        let resolution2 = ScreenResolution::new(DesktopSize::new(0, 0), DesktopVector::new(10, 10));
        assert!(resolution2.is_empty());

        let resolution3 = ScreenResolution::new(DesktopSize::new(1, 1), DesktopVector::new(0, 0));
        assert!(resolution3.is_empty());
    }

    #[test]
    fn scaling() {
        let resolution =
            ScreenResolution::new(DesktopSize::new(100, 100), DesktopVector::new(10, 10));
        assert!(DesktopSize::new(50, 50)
            .equals(&resolution.scale_dimensions_to_dpi(&DesktopVector::new(5, 5))));
        assert!(DesktopSize::new(200, 200)
            .equals(&resolution.scale_dimensions_to_dpi(&DesktopVector::new(20, 20))));
    }

    #[test]
    fn scaling_saturation() {
        let resolution = ScreenResolution::new(
            DesktopSize::new(10000000, 1000000),
            DesktopVector::new(1, 1),
        );
        let max_int = i32::MAX;
        assert!(DesktopSize::new(max_int, max_int)
            .equals(&resolution.scale_dimensions_to_dpi(&DesktopVector::new(1000000, 1000000))));
    }

    #[test]
    fn display_and_equality() {
        let resolution =
            ScreenResolution::new(DesktopSize::new(300, 200), DesktopVector::new(96, 96));
        assert_eq!(resolution.to_string(), "300x200 @ 96x96");
        assert!(resolution == resolution);
        assert_eq!(ScreenResolution::default().dpi(), &DesktopVector::new(0, 0));
    }
}
