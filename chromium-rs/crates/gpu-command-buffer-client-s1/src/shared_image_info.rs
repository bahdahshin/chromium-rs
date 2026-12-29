// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::SharedImageMetadata` and `gpu::SharedImageInfo`.
//! From `gpu/command_buffer/common/shared_image_info.h`.

use std::fmt;
use std::ops::{Deref, DerefMut};

use components_viz_s1::shared_image_format::SharedImageFormat;
use third_party_api::skia::AlphaType;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::surface_origin::SurfaceOrigin;
use ui_gfx_s3::color_space::ColorSpace;

use crate::shared_image_usage::SharedImageUsageSet;

/// The properties of a SharedImage.
#[derive(Clone, Debug)]
pub struct SharedImageMetadata {
    pub format: SharedImageFormat,
    pub size: Size,
    pub color_space: ColorSpace,
    pub surface_origin: SurfaceOrigin,
    pub alpha_type: AlphaType,
    pub usage: SharedImageUsageSet,
    pub array_layers: u32,
}

/// The C++ `CHECK_NE` in `SharedImageInfo`'s constructor: a premultiplied alpha
/// is not allowed for a multi-planar format that does not prefer an external
/// sampler. The C++ crashes; this port returns it as an error instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PremulAlphaForMultiplanarError {
    /// The debug label that was given.
    pub debug_label: String,
}

impl fmt::Display for PremulAlphaForMultiplanarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Premul alphatype for multiplanar format - label={}",
            self.debug_label
        )
    }
}

impl std::error::Error for PremulAlphaForMultiplanarError {}

/// `gpu::SharedImageInfo`: the metadata of a SharedImage, with its debug label.
///
/// The C++ struct derives from `SharedImageMetadata`. This type derefs to the
/// metadata, so the fields read the same way.
#[derive(Clone, Debug)]
pub struct SharedImageInfo {
    metadata: SharedImageMetadata,
    pub debug_label: String,
}

impl Deref for SharedImageInfo {
    type Target = SharedImageMetadata;

    fn deref(&self) -> &SharedImageMetadata {
        &self.metadata
    }
}

impl DerefMut for SharedImageInfo {
    fn deref_mut(&mut self) -> &mut SharedImageMetadata {
        &mut self.metadata
    }
}

impl SharedImageInfo {
    /// `SharedImageInfo(format, size, color_space, surface_origin, alpha_type,
    /// usage, debug_label, array_layers = 1)`. Returns an error where the C++
    /// `CHECK_NE` would fail.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        format: SharedImageFormat,
        size: Size,
        color_space: ColorSpace,
        surface_origin: SurfaceOrigin,
        alpha_type: AlphaType,
        usage: SharedImageUsageSet,
        debug_label: &str,
        array_layers: u32,
    ) -> Result<Self, PremulAlphaForMultiplanarError> {
        if format.is_multi_plane()
            && !format.prefers_external_sampler()
            && alpha_type == AlphaType::Premul
        {
            return Err(PremulAlphaForMultiplanarError {
                debug_label: debug_label.to_string(),
            });
        }
        Ok(Self {
            metadata: SharedImageMetadata {
                format,
                size,
                color_space,
                surface_origin,
                alpha_type,
                usage,
                array_layers,
            },
            debug_label: debug_label.to_string(),
        })
    }

    /// `SharedImageInfo(format, size, color_space, usage, debug_label,
    /// array_layers = 1)`: the top left origin, and the alpha type that the
    /// format needs. Single-plane and external sampler formats are premultiplied;
    /// other formats are unpremultiplied.
    pub fn new_with_default_origin(
        format: SharedImageFormat,
        size: Size,
        color_space: ColorSpace,
        usage: SharedImageUsageSet,
        debug_label: &str,
        array_layers: u32,
    ) -> Self {
        let alpha_type = if format.prefers_external_sampler() || format.is_single_plane() {
            AlphaType::Premul
        } else {
            AlphaType::Unpremul
        };
        Self {
            metadata: SharedImageMetadata {
                format,
                size,
                color_space,
                surface_origin: SurfaceOrigin::TopLeft,
                alpha_type,
                usage,
                array_layers,
            },
            debug_label: debug_label.to_string(),
        }
    }

    /// `SharedImageInfo(const SharedImageMetadata& meta, debug_label)`. It goes
    /// through the checked constructor, as the C++ does.
    pub fn from_metadata(
        meta: &SharedImageMetadata,
        debug_label: &str,
    ) -> Result<Self, PremulAlphaForMultiplanarError> {
        Self::new(
            meta.format,
            meta.size,
            meta.color_space,
            meta.surface_origin,
            meta.alpha_type,
            meta.usage,
            debug_label,
            meta.array_layers,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_viz_s1::shared_image_format::{
        MultiPlaneFormat, SharedImageFormat, SinglePlaneFormat,
    };

    fn rgba() -> SharedImageFormat {
        SinglePlaneFormat::RGBA_8888
    }

    fn nv12() -> SharedImageFormat {
        MultiPlaneFormat::NV12
    }

    #[test]
    fn default_origin_uses_premul_for_single_plane() {
        let info = SharedImageInfo::new_with_default_origin(
            rgba(),
            Size::new(4, 4),
            ColorSpace::default(),
            SharedImageUsageSet::default(),
            "label",
            1,
        );
        assert_eq!(info.alpha_type, AlphaType::Premul);
        assert_eq!(info.surface_origin, SurfaceOrigin::TopLeft);
        assert_eq!(info.debug_label, "label");
        assert_eq!(info.array_layers, 1);
    }

    #[test]
    fn default_origin_uses_unpremul_for_multi_plane() {
        let info = SharedImageInfo::new_with_default_origin(
            nv12(),
            Size::new(4, 4),
            ColorSpace::default(),
            SharedImageUsageSet::default(),
            "",
            1,
        );
        assert_eq!(info.alpha_type, AlphaType::Unpremul);
    }

    #[test]
    fn checked_constructor_rejects_premul_multi_plane() {
        let result = SharedImageInfo::new(
            nv12(),
            Size::new(4, 4),
            ColorSpace::default(),
            SurfaceOrigin::TopLeft,
            AlphaType::Premul,
            SharedImageUsageSet::default(),
            "nv12",
            1,
        );
        let error = result.err().map(|e| e.to_string());
        assert_eq!(
            error.as_deref(),
            Some("Premul alphatype for multiplanar format - label=nv12")
        );
    }

    #[test]
    fn checked_constructor_accepts_unpremul_and_single_plane_premul() {
        let result = SharedImageInfo::new(
            rgba(),
            Size::new(2, 2),
            ColorSpace::default(),
            SurfaceOrigin::BottomLeft,
            AlphaType::Premul,
            SharedImageUsageSet::default(),
            "rgba",
            3,
        );
        let info = match &result {
            Ok(info) => info,
            Err(error) => panic!("unexpected error: {error}"),
        };
        assert_eq!(info.surface_origin, SurfaceOrigin::BottomLeft);
        assert_eq!(info.array_layers, 3);
        assert_eq!(info.debug_label, "rgba");
    }

    #[test]
    fn from_metadata_keeps_the_fields() {
        let meta = SharedImageMetadata {
            format: rgba(),
            size: Size::new(8, 2),
            color_space: ColorSpace::default(),
            surface_origin: SurfaceOrigin::TopLeft,
            alpha_type: AlphaType::Unpremul,
            usage: SharedImageUsageSet::default(),
            array_layers: 2,
        };
        let result = SharedImageInfo::from_metadata(&meta, "meta");
        let info = match &result {
            Ok(info) => info,
            Err(error) => panic!("unexpected error: {error}"),
        };
        assert_eq!(info.array_layers, 2);
        assert_eq!(info.size, Size::new(8, 2));
        assert_eq!(info.debug_label, "meta");
    }
}
