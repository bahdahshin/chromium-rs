// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/config/gpu_feature_type.h`.

/// `gpu::GpuFeatureType`. Its discriminants index `GpuFeatureInfo::status_values`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum GpuFeatureType {
    Accelerated2dCanvas = 0,
    AcceleratedWebgl,
    AcceleratedVideoDecode,
    AcceleratedVideoEncode,
    GpuTileRasterization,
    AcceleratedWebgl2,
    AcceleratedGl,
    Vulkan,
    AcceleratedWebgpu,
    SkiaGraphite,
    Webnn,
    DirectRenderingDisplayCompositor,
    WebgpuOnVkViaGlInterop,
}

/// `NUMBER_OF_GPU_FEATURE_TYPES`. The mojo definition of `status_values` has
/// the same length.
pub const NUMBER_OF_GPU_FEATURE_TYPES: usize = 13;

const _: () =
    assert!(GpuFeatureType::WebgpuOnVkViaGlInterop as usize + 1 == NUMBER_OF_GPU_FEATURE_TYPES);
