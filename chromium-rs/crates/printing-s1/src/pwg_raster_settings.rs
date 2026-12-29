// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/pwg_raster_settings.h`.

use chromium_mojom::printing::mojom::print::DuplexMode;

/// `PwgRasterTransformType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PwgRasterTransformType {
    #[default]
    TransformNormal,
    TransformRotate180,
    TransformFlipHorizontal,
    TransformFlipVertical,
}

/// `TRANSFORM_TYPE_LAST`.
pub const TRANSFORM_TYPE_LAST: PwgRasterTransformType =
    PwgRasterTransformType::TransformFlipVertical;

/// Settings for rasterizing a PWG document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PwgRasterSettings {
    pub duplex_mode: DuplexMode,
    /// How to transform odd-numbered pages.
    pub odd_page_transform: PwgRasterTransformType,
    /// Rotate all pages (on top of odd-numbered page transform).
    pub rotate_all_pages: bool,
    /// Rasterize pages in reverse order.
    pub reverse_page_order: bool,
    /// Rasterize pages in color.
    pub use_color: bool,
}
