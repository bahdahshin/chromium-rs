// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/desktop_geometry.h`.

use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::geometry::vector2d::Vector2d;

/// The size and the dots per inch of a desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesktopResolution {
    dimensions: Size,
    dpi: Vector2d,
}

impl DesktopResolution {
    pub fn new(dimensions: Size, dpi: Vector2d) -> Self {
        Self { dimensions, dpi }
    }

    /// `DesktopResolution::dimensions`.
    pub fn dimensions(&self) -> Size {
        self.dimensions
    }

    /// `DesktopResolution::dpi`.
    pub fn dpi(&self) -> Vector2d {
        self.dpi
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_dimensions_and_dpi() {
        let resolution = DesktopResolution::new(Size::new(1920, 1080), Vector2d::new(96, 97));
        assert_eq!(resolution.dimensions(), Size::new(1920, 1080));
        assert_eq!(resolution.dpi(), Vector2d::new(96, 97));
    }
}
