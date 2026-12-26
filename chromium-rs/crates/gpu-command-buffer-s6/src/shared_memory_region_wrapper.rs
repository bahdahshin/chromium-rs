// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A mapped shared memory region from a GpuMemoryBuffer, split into planes.
//! Ports `gpu/command_buffer/service/shared_memory_region_wrapper.{h,cc}`.
//!
//! Mapping memory is an operating system call, so the caller supplies the
//! mapping through [`SharedMemoryMapper`].

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_base::token::Token;
use components_viz_s1::shared_image_format::{SharedImageFormat, SinglePlaneFormat};
use components_viz_s1::shared_image_format_utils::{
    shared_memory_offset_for_shared_image_format, shared_memory_plane_size_for_shared_image_format,
    shared_memory_row_size_for_shared_image_format, shared_memory_size_for_shared_image_format,
};
use ui_gfx_codec_s1::skia::{SkImageInfo, SkPixmap};
use ui_gfx_s1::geometry::Size;
use ui_gfx_s5::gpu_memory_buffer_handle::GpuMemoryBufferHandle;

/// `base::WritableSharedMemoryMapping`: the mapped memory of a region, as this
/// module reads it.
pub trait SharedMemoryMapping {
    /// `GetMemoryAsSpan<const uint8_t>()`: the mapped bytes.
    fn memory(&self) -> &[u8];
    /// `guid()`: the GUID of the region that was mapped.
    fn guid(&self) -> Token;
}

/// The operating system calls that the wrapper needs.
pub trait SharedMemoryMapper {
    /// `region.MapAt(offset, size)`: maps `size` bytes of `region` from `offset`.
    /// Returns `None` if the mapping fails, including when the region is too small.
    fn map_at(
        &self,
        region: &UnsafeSharedMemoryRegion,
        offset: u64,
        size: usize,
    ) -> Option<Box<dyn SharedMemoryMapping>>;

    /// `base::SysInfo::VMAllocationGranularity()`: the offset of a mapping must be a
    /// multiple of this.
    fn vm_allocation_granularity(&self) -> usize;
}

/// The position of one plane in the mapping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PlaneData {
    /// The offset of the plane from the start of the mapping.
    offset: usize,
    /// The size of the plane, in bytes.
    size: usize,
    /// The row stride of the plane, in bytes.
    stride: usize,
}

/// `SkPixmap::computeByteSize()`: the bytes that the pixels of `info` take with
/// rows of `row_bytes`. Zero for an image with no rows. `None` if it overflows.
fn pixmap_byte_size(info: &SkImageInfo, row_bytes: usize) -> Option<usize> {
    if info.height() <= 0 {
        return Some(0);
    }
    let rows = usize::try_from(info.height() - 1).ok()?;
    rows.checked_mul(row_bytes)?
        .checked_add(info.min_row_bytes())
}

/// `RowByteAlignmentForSharedImageFormatFirstPlane`: the alignment of the rows
/// of the first plane. `None` for a multi-plane format that does not give one.
fn row_byte_alignment_for_first_plane(format: SharedImageFormat) -> Option<usize> {
    if format == SinglePlaneFormat::RGBA_F16 {
        return Some(8);
    }
    if format.is_single_plane() {
        return Some(4);
    }
    usize::try_from(format.multiplanar_storage_bytes_per_channel()?).ok()
}

/// `ValidateStride`: whether `stride` works for pixels of `size` and `format`.
fn validate_stride(size: Size, format: SharedImageFormat, stride: u32) -> bool {
    let Ok(stride) = usize::try_from(stride) else {
        return false;
    };
    // Only the first plane is checked, since different plane strides are not
    // handled anyway.
    let Some(alignment) = row_byte_alignment_for_first_plane(format) else {
        return false;
    };
    if alignment == 0 || stride % alignment != 0 {
        return false;
    }
    let Some(min_width_in_bytes) =
        shared_memory_row_size_for_shared_image_format(format, 0, size.width())
    else {
        return false;
    };
    stride >= min_width_in_bytes
}

/// Wrapper for a shared memory region from a GpuMemoryBuffer with the
/// shared-memory type.
#[derive(Default)]
pub struct SharedMemoryRegionWrapper {
    mapping: Option<Box<dyn SharedMemoryMapping>>,
    planes: Vec<PlaneData>,
}

impl SharedMemoryRegionWrapper {
    /// `SharedMemoryRegionWrapper()`: no mapping.
    pub fn new() -> Self {
        Self::default()
    }

    /// Validates that `size`, the stride and `format` make sense, and maps the
    /// memory of `handle`. The memory stays mapped until this wrapper is dropped.
    /// Returns false if the handle has no region, the stride, the size or the
    /// mapping is not valid.
    ///
    /// # Panics
    ///
    /// Panics if the wrapper is already initialized in debug builds (`DCHECK`).
    pub fn initialize(
        &mut self,
        mapper: &dyn SharedMemoryMapper,
        handle: &GpuMemoryBufferHandle,
        size: Size,
        format: SharedImageFormat,
    ) -> bool {
        debug_assert!(!self.is_valid());
        // A handle without a shared memory region has no memory to map.
        let Some(region) = handle.region() else {
            return false;
        };
        if !region.is_valid() {
            return false;
        }
        if !validate_stride(size, format, handle.stride) {
            return false;
        }
        let Some(buffer_size) = shared_memory_size_for_shared_image_format(format, size) else {
            return false;
        };

        // Maps as little address space as possible, from a multiple of the
        // allocation granularity.
        let allocation_granularity = mapper.vm_allocation_granularity();
        if allocation_granularity == 0 {
            return false;
        }
        let offset = usize::try_from(handle.offset).unwrap_or(usize::MAX);
        let memory_offset = offset % allocation_granularity;
        let map_offset = allocation_granularity * (offset / allocation_granularity);
        let Some(map_size) = buffer_size.checked_add(memory_offset) else {
            return false;
        };

        let Some(mapping) = mapper.map_at(region, map_offset as u64, map_size) else {
            return false;
        };
        if mapping.memory().len() < map_size {
            return false;
        }

        let Ok(num_planes) = usize::try_from(format.number_of_planes()) else {
            return false;
        };
        let mut planes = vec![PlaneData::default(); num_planes];
        // The offset and stride only make sense for a handle of one plane. The
        // stride is the expected stride of the first plane, and the offset is 0.
        debug_assert_eq!(
            usize::try_from(handle.stride).ok(),
            shared_memory_row_size_for_shared_image_format(format, 0, size.width())
        );
        debug_assert_eq!(handle.offset, 0);
        for (plane_index, plane) in planes.iter_mut().enumerate() {
            let Ok(plane_index) = i32::try_from(plane_index) else {
                return false;
            };
            let plane_offset =
                shared_memory_offset_for_shared_image_format(format, plane_index, size);
            let (Some(plane_size), Some(stride)) = (
                shared_memory_plane_size_for_shared_image_format(format, plane_index, size),
                shared_memory_row_size_for_shared_image_format(format, plane_index, size.width()),
            ) else {
                return false;
            };
            plane.offset = memory_offset + plane_offset;
            plane.size = plane_size;
            plane.stride = stride;
        }

        self.mapping = Some(mapping);
        self.planes = planes;
        true
    }

    /// Returns true if the memory is mapped.
    pub fn is_valid(&self) -> bool {
        self.mapping.is_some()
    }

    /// The memory of plane `plane_index`. Empty if the wrapper is not valid, or
    /// the index is not a plane.
    pub fn get_memory(&self, plane_index: i32) -> &[u8] {
        let Some(plane) = usize::try_from(plane_index)
            .ok()
            .and_then(|index| self.planes.get(index))
        else {
            return &[];
        };
        self.memory_at(plane.offset, plane.size)
    }

    /// The row stride of plane `plane_index`, in bytes. 0 if the index is not a
    /// plane.
    pub fn get_stride(&self, plane_index: i32) -> usize {
        usize::try_from(plane_index)
            .ok()
            .and_then(|index| self.planes.get(index))
            .map_or(0, |plane| plane.stride)
    }

    /// The `SkPixmap` for plane `plane_index`, with `info` and the plane's stride.
    /// It borrows the plane's memory.
    pub fn make_pixmap_for_plane(&self, info: SkImageInfo, plane_index: i32) -> SkPixmap<'_> {
        let plane_memory = self.get_memory(plane_index);
        let stride = self.get_stride(plane_index);
        // computeByteSize(): the rows, all but the last full stride, and the last
        // row's bytes. It must fit in the plane.
        debug_assert!(
            pixmap_byte_size(&info, stride).is_some_and(|bytes| bytes <= plane_memory.len()),
            "the pixmap must fit in the plane"
        );
        SkPixmap::new(info, stride, plane_memory)
    }

    /// The memory from the start of the first plane to the end of the mapping.
    /// It is empty if the wrapper is not valid.
    pub fn get_memory_planes(&self) -> &[u8] {
        let Some(first) = self.planes.first() else {
            return &[];
        };
        match self.mapping.as_ref() {
            Some(mapping) => mapping.memory().get(first.offset..).unwrap_or(&[]),
            None => &[],
        }
    }

    /// The GUID of the mapping. Empty if the wrapper is not valid.
    pub fn get_mapping_guid(&self) -> Token {
        self.mapping
            .as_ref()
            .map_or_else(Token::default, |mapping| mapping.guid())
    }

    /// The bytes `offset..offset + size` of the mapping, or empty if they are not
    /// in it.
    fn memory_at(&self, offset: usize, size: usize) -> &[u8] {
        let Some(mapping) = self.mapping.as_ref() else {
            return &[];
        };
        let Some(end) = offset.checked_add(size) else {
            return &[];
        };
        mapping.memory().get(offset..end).unwrap_or(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
    use components_viz_s1::shared_image_format::{MultiPlaneFormat, SinglePlaneFormat};
    use components_viz_s1::shared_image_format_utils::{
        shared_memory_row_size_for_shared_image_format, to_closest_sk_color_type, SkColorType,
    };
    use gpu_command_buffer_client_s1::shared_image_usage::{
        SharedImageUsageSet, SHARED_IMAGE_USAGE_CPU_READ, SHARED_IMAGE_USAGE_CPU_WRITE_ONLY,
        SHARED_IMAGE_USAGE_RASTER_COPY_SOURCE,
    };
    use std::fs::{File, OpenOptions};
    use std::os::fd::OwnedFd;
    use std::os::unix::fs::FileExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    use third_party_api::skia::ColorType;
    use ui_gfx_s5::gpu_memory_buffer_handle::GpuMemoryBufferType;

    /// The granularity of mappings on Linux.
    const PAGE_SIZE: usize = 4096;

    /// A mapping that holds a copy of the bytes. A real mapping shares them with
    /// the region, which needs `unsafe` code.
    struct CopiedMapping {
        memory: Vec<u8>,
        guid: Token,
    }

    impl SharedMemoryMapping for CopiedMapping {
        fn memory(&self) -> &[u8] {
            &self.memory
        }

        fn guid(&self) -> Token {
            self.guid
        }
    }

    /// Copies the bytes of the region. It fails when the mapping would go past
    /// the end of the region, as a mapping of a region that is too small.
    struct CopyingMapper;

    impl SharedMemoryMapper for CopyingMapper {
        fn map_at(
            &self,
            region: &UnsafeSharedMemoryRegion,
            offset: u64,
            size: usize,
        ) -> Option<Box<dyn SharedMemoryMapping>> {
            let (fd, region_size, guid) = region.duplicate().into_parts()?;
            let end = offset.checked_add(u64::try_from(size).ok()?)?;
            if end > u64::try_from(region_size).ok()? {
                return None;
            }
            let file = File::from(fd);
            let mut memory = vec![0u8; size];
            file.read_exact_at(&mut memory, offset).ok()?;
            Some(Box::new(CopiedMapping { memory, guid }))
        }

        fn vm_allocation_granularity(&self) -> usize {
            PAGE_SIZE
        }
    }

    /// A shared memory handle of `size` and `format`, as the factory that is not
    /// ported makes them: the region holds exactly the bytes of the format, and
    /// the stride is the row size of the first plane.
    fn create_gpu_memory_buffer_handle(
        size: Size,
        format: SharedImageFormat,
    ) -> GpuMemoryBufferHandle {
        let buffer_size = shared_memory_size_for_shared_image_format(format, size)
            .expect("the size of the format");
        create_handle_with_region_size(buffer_size, size, format)
    }

    /// A handle whose region has `region_size` bytes, with the stride of `format`
    /// at `size`.
    fn create_handle_with_region_size(
        region_size: usize,
        size: Size,
        format: SharedImageFormat,
    ) -> GpuMemoryBufferHandle {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "shared-memory-region-wrapper-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .expect("create the region file");
        // The file is unlinked at once. Its descriptor keeps the memory.
        std::fs::remove_file(&path).expect("remove the region file");
        file.set_len(u64::try_from(region_size).expect("size fits"))
            .expect("set the region size");
        let region = UnsafeSharedMemoryRegion::new(
            OwnedFd::from(file),
            region_size,
            Token {
                high: 1,
                low: COUNTER.load(Ordering::Relaxed),
            },
        );
        let mut handle =
            GpuMemoryBufferHandle::from_shared_memory_region(region).expect("a valid region");
        handle.stride = u32::try_from(
            shared_memory_row_size_for_shared_image_format(format, 0, size.width())
                .expect("a row size"),
        )
        .expect("stride fits");
        handle
    }

    #[test]
    fn single_plane_rgba_8888() {
        let size = Size::new(100, 100);
        let format = SinglePlaneFormat::RGBA_8888;
        let handle = create_gpu_memory_buffer_handle(size, format);
        let mut wrapper = SharedMemoryRegionWrapper::new();
        assert!(wrapper.initialize(&CopyingMapper, &handle, size, format));
        assert_eq!(wrapper.get_memory(0).len(), 40000);
    }

    #[test]
    fn multi_plane_y_uv_420() {
        let size = Size::new(100, 100);
        let format = MultiPlaneFormat::NV12;
        let handle = create_gpu_memory_buffer_handle(size, format);
        let mut wrapper = SharedMemoryRegionWrapper::new();
        assert!(wrapper.initialize(&CopyingMapper, &handle, size, format));

        let memory_planes = wrapper.get_memory_planes();
        let memory_y_plane = wrapper.get_memory(0);
        let memory_uv_plane = wrapper.get_memory(1);
        // The Y plane is 100*100*1 bytes, and the UV plane is 50*50*2 bytes after
        // it.
        assert_eq!(memory_y_plane.as_ptr(), memory_planes.as_ptr());
        assert_eq!(memory_y_plane.len(), 10000);
        assert_eq!(memory_uv_plane.as_ptr(), memory_planes[10000..].as_ptr());
        assert_eq!(memory_uv_plane.len(), 5000);
    }

    #[test]
    fn multi_plane_y_v_u_420() {
        let size = Size::new(100, 100);
        let format = MultiPlaneFormat::YV12;
        let handle = create_gpu_memory_buffer_handle(size, format);
        let mut wrapper = SharedMemoryRegionWrapper::new();
        assert!(wrapper.initialize(&CopyingMapper, &handle, size, format));

        let memory_planes = wrapper.get_memory_planes();
        let memory_y_plane = wrapper.get_memory(0);
        let memory_v_plane = wrapper.get_memory(1);
        let memory_u_plane = wrapper.get_memory(2);
        // The Y plane is 100*100*1 bytes, the V plane is 50*50*1 bytes after it,
        // and the U plane is 50*50*1 bytes after the V plane.
        assert_eq!(memory_y_plane.as_ptr(), memory_planes.as_ptr());
        assert_eq!(memory_y_plane.len(), 10000);
        assert_eq!(memory_v_plane.as_ptr(), memory_planes[10000..].as_ptr());
        assert_eq!(memory_v_plane.len(), 2500);
        assert_eq!(memory_u_plane.as_ptr(), memory_planes[12500..].as_ptr());
        assert_eq!(memory_u_plane.len(), 2500);
    }

    #[test]
    fn buffer_too_small_wrong_format() {
        let size = Size::new(100, 100);
        let format = MultiPlaneFormat::NV12;
        // A region for R_8, which is too small for NV12.
        let handle = create_gpu_memory_buffer_handle(size, SinglePlaneFormat::R_8);
        let mut wrapper = SharedMemoryRegionWrapper::new();
        assert!(!wrapper.initialize(&CopyingMapper, &handle, size, format));
        assert!(!wrapper.is_valid());
    }

    #[test]
    fn buffer_too_small_wrong_size() {
        let size = Size::new(100, 100);
        let format = MultiPlaneFormat::NV12;
        let handle = create_gpu_memory_buffer_handle(size, format);
        let mut wrapper = SharedMemoryRegionWrapper::new();
        assert!(!wrapper.initialize(&CopyingMapper, &handle, Size::new(200, 200), format));
        assert!(!wrapper.is_valid());
    }

    #[test]
    fn handle_without_region_is_rejected() {
        let size = Size::new(100, 100);
        let format = SinglePlaneFormat::RGBA_8888;
        let mut handle = create_gpu_memory_buffer_handle(size, format);
        let _ = handle.clone_handle();
        // A handle that is not a shared memory buffer has no region.
        let empty = GpuMemoryBufferHandle::default();
        let mut wrapper = SharedMemoryRegionWrapper::new();
        assert!(!wrapper.initialize(&CopyingMapper, &empty, size, format));
        handle.stride = 0;
        assert!(!wrapper.initialize(&CopyingMapper, &handle, size, format));
    }

    #[test]
    fn stride_must_be_aligned_and_wide_enough() {
        let size = Size::new(100, 100);
        let format = SinglePlaneFormat::RGBA_8888;
        let mut handle = create_gpu_memory_buffer_handle(size, format);
        let mut wrapper = SharedMemoryRegionWrapper::new();
        // Not a multiple of 4.
        handle.stride = 402;
        assert!(!wrapper.initialize(&CopyingMapper, &handle, size, format));
        // Narrower than a row.
        handle.stride = 396;
        assert!(!wrapper.initialize(&CopyingMapper, &handle, size, format));
        // Wider rows pass the check. The C++ DCHECKs that the stride is the row
        // size when the wrapper is initialized, so only the check is tested.
        assert!(validate_stride(size, format, 408));
        assert!(!validate_stride(size, format, 400 - 4));
    }

    #[test]
    fn pixmap_byte_size_counts_rows_like_skia() {
        use ui_gfx_codec_s1::skia::{SkAlphaType, SkColorType};
        // 4 pixels of 4 bytes make a row of 16 bytes. The last row needs only
        // those bytes, so two rows at a stride of 20 take 20 + 16 bytes.
        let two_rows = SkImageInfo::make(4, 2, SkColorType::Rgba8888, SkAlphaType::Premul);
        assert_eq!(pixmap_byte_size(&two_rows, 20), Some(36));
        // An image with no rows takes no bytes, whatever the stride.
        let no_rows = SkImageInfo::make(4, 0, SkColorType::Rgba8888, SkAlphaType::Premul);
        assert_eq!(pixmap_byte_size(&no_rows, 20), Some(0));
        assert_eq!(pixmap_byte_size(&no_rows, 0), Some(0));
    }

    #[test]
    fn get_memory_out_of_range_is_empty() {
        let size = Size::new(100, 100);
        let format = SinglePlaneFormat::RGBA_8888;
        let handle = create_gpu_memory_buffer_handle(size, format);
        let mut wrapper = SharedMemoryRegionWrapper::new();
        assert!(wrapper.initialize(&CopyingMapper, &handle, size, format));
        assert!(wrapper.get_memory(1).is_empty());
        assert!(wrapper.get_memory(-1).is_empty());
        assert_eq!(wrapper.get_stride(1), 0);
        let region_guid = handle.region().and_then(|region| region.guid()).copied();
        assert_eq!(Some(wrapper.get_mapping_guid()), region_guid);
    }

    /// `SharedImageBackingFactory::CanCreateSharedImage` for the shared memory
    /// factory, with the `IsSupported` check of
    /// `SharedMemoryImageBackingFactory`. No crate ports that factory yet, so
    /// its valid usages and its checks are written here, in the C++ order. The
    /// `thread_safe`, GrContext type and pixel data arguments are not read by
    /// `IsSupported`, so they are not parameters here.
    fn shared_memory_factory_can_create_shared_image(
        usage: SharedImageUsageSet,
        format: SharedImageFormat,
        gmb_type: GpuMemoryBufferType,
    ) -> bool {
        // The constructor of SharedMemoryImageBackingFactory.
        let valid_usages = SharedImageUsageSet::from_usages(&[
            SHARED_IMAGE_USAGE_CPU_WRITE_ONLY,
            SHARED_IMAGE_USAGE_CPU_READ,
            SHARED_IMAGE_USAGE_RASTER_COPY_SOURCE,
        ]);
        if !valid_usages.has_all(usage) {
            return false;
        }
        if gmb_type != GpuMemoryBufferType::SharedMemoryBuffer {
            return false;
        }
        // The backing wraps the memory in pixmaps of the image size, which needs
        // a colour type at that size. Packed Y210 has kUnknown_SkColorType, which
        // `to_closest_sk_color_type` returns as `ColorType::Unknown`.
        if format.is_single_plane()
            && to_closest_sk_color_type(format) == Some(SkColorType::Color(ColorType::Unknown))
        {
            return false;
        }
        true
    }

    #[test]
    fn shared_memory_image_backing_factory_y210_unsupported() {
        let usage = SharedImageUsageSet::from_usages(&[SHARED_IMAGE_USAGE_CPU_WRITE_ONLY]);
        assert!(shared_memory_factory_can_create_shared_image(
            usage,
            SinglePlaneFormat::Y410,
            GpuMemoryBufferType::SharedMemoryBuffer,
        ));
        assert!(!shared_memory_factory_can_create_shared_image(
            usage,
            SinglePlaneFormat::Y210,
            GpuMemoryBufferType::SharedMemoryBuffer,
        ));
    }
}
