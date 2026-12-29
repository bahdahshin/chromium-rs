// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/shared_image/shared_memory_image_backing_factory.{h,cc}`.
//!
//! The factory's backings (`SharedMemoryImageBacking`) and its base class
//! (`SharedImageBackingFactory`) are not ported, so this module has the checks
//! and the handle creation of the factory as plain functions. The class
//! itself, and its two `CreateSharedImage` methods, are not here.

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use components_viz_s1::shared_image_format::SharedImageFormat;
use components_viz_s1::shared_image_format_utils::{
    shared_memory_row_size_for_shared_image_format, shared_memory_size_for_shared_image_format,
    to_closest_sk_color_type, SkColorType,
};
use gpu_command_buffer_client_s1::shared_image_usage::{
    SharedImageUsageSet, SHARED_IMAGE_USAGE_CPU_READ, SHARED_IMAGE_USAGE_CPU_WRITE_ONLY,
    SHARED_IMAGE_USAGE_RASTER_COPY_SOURCE,
};
use third_party_api::skia::ColorType;
use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gfx_s1::geometry::Size;
use ui_gfx_s5::gpu_memory_buffer_handle::{GpuMemoryBufferHandle, GpuMemoryBufferType};

/// `base::UnsafeSharedMemoryRegion::Create`: a new region of `size` bytes. The
/// operating system call is supplied by the caller, since this crate has no
/// `unsafe` code. An invalid region means the creation failed.
pub trait SharedMemoryRegionCreator {
    /// Creates a region of `size` bytes.
    fn create(&self, size: usize) -> UnsafeSharedMemoryRegion;
}

/// `SharedMemoryImageBackingFactory::IsBufferUsageSupported`: whether a buffer
/// with `buffer_usage` can be a shared memory buffer.
pub fn is_buffer_usage_supported(buffer_usage: BufferUsage) -> bool {
    match buffer_usage {
        BufferUsage::GpuRead
        | BufferUsage::GpuReadCpuReadWrite
        | BufferUsage::ScanoutCpuReadWrite
        | BufferUsage::ScanoutFrontRendering => true,
        BufferUsage::Scanout
        | BufferUsage::ScanoutCameraReadWrite
        | BufferUsage::CameraAndCpuReadWrite
        | BufferUsage::ScanoutVdaWrite
        | BufferUsage::ProtectedScanout
        | BufferUsage::ProtectedScanoutVdaWrite
        | BufferUsage::ScanoutVeaCpuRead
        | BufferUsage::VeaReadCameraAndCpuReadWrite => false,
    }
}

/// `SharedMemoryImageBackingFactory::IsSizeValidForFormat`: a multi-planar
/// image must have a width and height that are multiples of the subsampling
/// scale of its format. Single-plane images are always valid.
pub fn is_size_valid_for_format(size: Size, format: SharedImageFormat) -> bool {
    if format.is_single_plane() {
        return true;
    }
    // The C++ reads the scale without a check. A multi-planar format always has
    // one, so the `None` case is returned as invalid.
    let Some((width_scale, height_scale)) = format.get_subsampling_scale() else {
        return false;
    };
    size.width() % width_scale == 0 && size.height() % height_scale == 0
}

/// `SharedMemoryImageBackingFactory::CreateGpuMemoryBufferHandle`: a shared
/// memory handle with a new region that holds the bytes of `format` at `size`,
/// and the row stride of the first plane. The handle is empty when the size of
/// the format cannot be computed, or the region cannot be created.
///
/// The C++ CHECKs that the row size exists, after the region is made. Here an
/// empty handle is returned in that case, which cannot happen for a size and
/// format that passed the first step.
pub fn create_gpu_memory_buffer_handle(
    creator: &dyn SharedMemoryRegionCreator,
    size: Size,
    format: SharedImageFormat,
) -> GpuMemoryBufferHandle {
    let Some(buffer_size) = shared_memory_size_for_shared_image_format(format, size) else {
        return GpuMemoryBufferHandle::default();
    };
    let region = creator.create(buffer_size);
    if !region.is_valid() {
        return GpuMemoryBufferHandle::default();
    }
    let Some(mut handle) = GpuMemoryBufferHandle::from_shared_memory_region(region) else {
        return GpuMemoryBufferHandle::default();
    };
    // The handle keeps its offset of 0, which `from_shared_memory_region` sets.
    let Some(row_size) = shared_memory_row_size_for_shared_image_format(format, 0, size.width())
    else {
        return GpuMemoryBufferHandle::default();
    };
    // `static_cast<uint32_t>` truncates, as the C++ does.
    handle.stride = row_size as u32;
    handle
}

/// The usages that the constructor of `SharedMemoryImageBackingFactory` passes
/// to `SharedImageBackingFactory`: CPU write only, CPU read and raster copy
/// source.
pub fn valid_usages() -> SharedImageUsageSet {
    SharedImageUsageSet::from_usages(&[
        SHARED_IMAGE_USAGE_CPU_WRITE_ONLY,
        SHARED_IMAGE_USAGE_CPU_READ,
        SHARED_IMAGE_USAGE_RASTER_COPY_SOURCE,
    ])
}

/// `SharedMemoryImageBackingFactory::IsSupported`. The C++ does not read the
/// usage, thread safety, GrContext type or pixel data, so they are not
/// parameters here.
///
/// The backing wraps the memory in pixmaps of the image size, which needs a
/// colour type at that size. Packed Y210 has none.
pub fn is_supported(gmb_type: GpuMemoryBufferType, format: SharedImageFormat) -> bool {
    if gmb_type != GpuMemoryBufferType::SharedMemoryBuffer {
        return false;
    }
    if format.is_single_plane()
        && to_closest_sk_color_type(format) == Some(SkColorType::Color(ColorType::Unknown))
    {
        return false;
    }
    true
}

/// `SharedImageBackingFactory::CanCreateSharedImage`: the usage must be in
/// `valid_usages`, and then `IsSupported` decides. The base class file is not
/// claimed by this crate, so the valid usages are an argument; the factory
/// passes [`valid_usages`].
pub fn can_create_shared_image(
    valid_usages: SharedImageUsageSet,
    usage: SharedImageUsageSet,
    format: SharedImageFormat,
    gmb_type: GpuMemoryBufferType,
) -> bool {
    valid_usages.has_all(usage) && is_supported(gmb_type, format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_viz_s1::shared_image_format::SinglePlaneFormat;

    #[test]
    fn shared_memory_image_backing_factory_y210_unsupported() {
        let usage = SharedImageUsageSet::from_usages(&[SHARED_IMAGE_USAGE_CPU_WRITE_ONLY]);
        assert!(can_create_shared_image(
            valid_usages(),
            usage,
            SinglePlaneFormat::Y410,
            GpuMemoryBufferType::SharedMemoryBuffer,
        ));
        assert!(!can_create_shared_image(
            valid_usages(),
            usage,
            SinglePlaneFormat::Y210,
            GpuMemoryBufferType::SharedMemoryBuffer,
        ));
    }
}
