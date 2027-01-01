// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/shared_image_metadata_mojom_traits.h`: the getters that
//! the mojom writer uses for `gpu::SharedImageMetadata`, and the checks of the
//! reader.
//!
//! The reader of the C++ takes the fields from the mojom data view, and each read can
//! fail. Here the caller converts each field first, and passes `None` where the C++
//! read fails.

use components_viz_s1::shared_image_format::SharedImageFormat;
use gpu_command_buffer_client_s1::shared_image_info::SharedImageMetadata;
use gpu_command_buffer_client_s1::shared_image_usage::SharedImageUsageSet;
use third_party_api::skia::AlphaType;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::surface_origin::SurfaceOrigin;
use ui_gfx_s3::color_space::ColorSpace;

/// `StructTraits<...>::format`.
pub fn format(metadata: &SharedImageMetadata) -> &SharedImageFormat {
    &metadata.format
}

/// `StructTraits<...>::size`.
pub fn size(metadata: &SharedImageMetadata) -> &Size {
    &metadata.size
}

/// `StructTraits<...>::color_space`.
pub fn color_space(metadata: &SharedImageMetadata) -> &ColorSpace {
    &metadata.color_space
}

/// `StructTraits<...>::surface_origin`.
pub fn surface_origin(metadata: &SharedImageMetadata) -> &SurfaceOrigin {
    &metadata.surface_origin
}

/// `StructTraits<...>::alpha_type`.
pub fn alpha_type(metadata: &SharedImageMetadata) -> &AlphaType {
    &metadata.alpha_type
}

/// `StructTraits<...>::usage`: the mask of the usage set.
pub fn usage(metadata: &SharedImageMetadata) -> u32 {
    u32::from(metadata.usage)
}

/// `StructTraits<...>::array_layers`.
///
/// # Panics
///
/// When there are no array layers, as the C++ `CHECK` ends the process.
pub fn array_layers(metadata: &SharedImageMetadata) -> u32 {
    assert!(metadata.array_layers >= 1);
    metadata.array_layers
}

/// The fields of the mojom data view, each converted by the caller. `None` is a
/// field whose read fails.
pub struct SharedImageMetadataFields {
    pub format: Option<SharedImageFormat>,
    pub size: Option<Size>,
    pub color_space: Option<ColorSpace>,
    pub surface_origin: Option<SurfaceOrigin>,
    pub alpha_type: Option<AlphaType>,
    pub usage: u32,
    pub array_layers: u32,
}

/// `StructTraits<...>::Read`. Returns `None` where the C++ returns false: a
/// field that fails to read, no array layers, or a multi-plane format with an
/// alpha type that is premultiplied and does not prefer the external sampler.
pub fn read(fields: SharedImageMetadataFields) -> Option<SharedImageMetadata> {
    if fields.array_layers < 1 {
        return None;
    }
    let format = fields.format?;
    let size = fields.size?;
    let color_space = fields.color_space?;
    let surface_origin = fields.surface_origin?;
    let alpha_type = fields.alpha_type?;
    if format.is_multi_plane()
        && !format.prefers_external_sampler()
        && alpha_type == AlphaType::Premul
    {
        return None;
    }
    Some(SharedImageMetadata {
        format,
        size,
        color_space,
        surface_origin,
        alpha_type,
        usage: SharedImageUsageSet::from_mask(fields.usage),
        array_layers: fields.array_layers,
    })
}
