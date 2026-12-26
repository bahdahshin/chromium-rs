// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/pdf_render_settings.h`.

use ui_gfx_s1::geometry::{Point, Size};
use ui_gfx_s2::geometry::Rect;

/// `PdfRenderSettings::Mode`. Only `NORMAL` is on Linux and ChromeOS. The
/// Windows-only modes are not ported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
}

/// The last mode for this platform, `PdfRenderSettings::LAST`.
pub const LAST: Mode = Mode::Normal;

/// Defining PDF rendering settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PdfRenderSettings {
    pub area: Rect,
    pub offsets: Point,
    pub dpi: Size,
    pub autorotate: bool,
    pub use_color: bool,
    pub mode: Mode,
}

impl Default for PdfRenderSettings {
    /// `PdfRenderSettings()`: colour on, no autorotation, normal mode.
    fn default() -> Self {
        Self {
            area: Rect::default(),
            offsets: Point::default(),
            dpi: Size::default(),
            autorotate: false,
            use_color: true,
            mode: Mode::Normal,
        }
    }
}

impl PdfRenderSettings {
    pub fn new(
        area: Rect,
        offsets: Point,
        dpi: Size,
        autorotate: bool,
        use_color: bool,
        mode: Mode,
    ) -> Self {
        Self {
            area,
            offsets,
            dpi,
            autorotate,
            use_color,
            mode,
        }
    }
}
