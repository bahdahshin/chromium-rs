// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/buffer_types_mojom_traits.h` and `.cc`: the mojom conversions
//! of `gfx::BufferUsage` and `gfx::GpuMemoryBufferHandle`.
//!
//! The C++ code is built only for Blink (`USE_BLINK`). The code of this file is
//! always here.
//!
//! The platform handle of a buffer is a union, whose traits are in
//! `native_handle_types_mojom_traits`. No slice ports that header. The
//! conversion of the union is the trait [`GpuMemoryBufferPlatformHandleTraits`],
//! which the caller implements.

use chromium_mojom::ui::gfx::mojom::buffer_types as mojom;
use chromium_mojom::ui::gfx::mojom::native_handle_types::GpuMemoryBufferPlatformHandle;
use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gfx_s5::gpu_memory_buffer_handle::GpuMemoryBufferHandle;

/// `EnumTraits<gfx::mojom::BufferUsage, gfx::BufferUsage>::ToMojom`.
pub fn buffer_usage_to_mojom(input: BufferUsage) -> mojom::BufferUsage {
    match input {
        BufferUsage::GpuRead => mojom::BufferUsage::GPU_READ,
        BufferUsage::Scanout => mojom::BufferUsage::SCANOUT,
        BufferUsage::ScanoutCameraReadWrite => mojom::BufferUsage::SCANOUT_CAMERA_READ_WRITE,
        BufferUsage::CameraAndCpuReadWrite => mojom::BufferUsage::CAMERA_AND_CPU_READ_WRITE,
        BufferUsage::ScanoutCpuReadWrite => mojom::BufferUsage::SCANOUT_CPU_READ_WRITE,
        BufferUsage::ScanoutVdaWrite => mojom::BufferUsage::SCANOUT_VDA_WRITE,
        BufferUsage::ProtectedScanout => mojom::BufferUsage::PROTECTED_SCANOUT,
        BufferUsage::ProtectedScanoutVdaWrite => mojom::BufferUsage::PROTECTED_SCANOUT_VDA_WRITE,
        BufferUsage::GpuReadCpuReadWrite => mojom::BufferUsage::GPU_READ_CPU_READ_WRITE,
        BufferUsage::ScanoutVeaCpuRead => mojom::BufferUsage::SCANOUT_VEA_CPU_READ,
        BufferUsage::VeaReadCameraAndCpuReadWrite => {
            mojom::BufferUsage::VEA_READ_CAMERA_AND_CPU_READ_WRITE
        }
        BufferUsage::ScanoutFrontRendering => mojom::BufferUsage::SCANOUT_FRONT_RENDERING,
    }
}

/// `EnumTraits<gfx::mojom::BufferUsage, gfx::BufferUsage>::FromMojom`.
pub fn buffer_usage_from_mojom(input: mojom::BufferUsage) -> BufferUsage {
    match input {
        mojom::BufferUsage::GPU_READ => BufferUsage::GpuRead,
        mojom::BufferUsage::SCANOUT => BufferUsage::Scanout,
        mojom::BufferUsage::SCANOUT_CAMERA_READ_WRITE => BufferUsage::ScanoutCameraReadWrite,
        mojom::BufferUsage::CAMERA_AND_CPU_READ_WRITE => BufferUsage::CameraAndCpuReadWrite,
        mojom::BufferUsage::SCANOUT_CPU_READ_WRITE => BufferUsage::ScanoutCpuReadWrite,
        mojom::BufferUsage::SCANOUT_VDA_WRITE => BufferUsage::ScanoutVdaWrite,
        mojom::BufferUsage::PROTECTED_SCANOUT => BufferUsage::ProtectedScanout,
        mojom::BufferUsage::PROTECTED_SCANOUT_VDA_WRITE => BufferUsage::ProtectedScanoutVdaWrite,
        mojom::BufferUsage::GPU_READ_CPU_READ_WRITE => BufferUsage::GpuReadCpuReadWrite,
        mojom::BufferUsage::SCANOUT_VEA_CPU_READ => BufferUsage::ScanoutVeaCpuRead,
        mojom::BufferUsage::VEA_READ_CAMERA_AND_CPU_READ_WRITE => {
            BufferUsage::VeaReadCameraAndCpuReadWrite
        }
        mojom::BufferUsage::SCANOUT_FRONT_RENDERING => BufferUsage::ScanoutFrontRendering,
    }
}

/// The union traits of the platform handle of a `GpuMemoryBufferHandle`.
pub trait GpuMemoryBufferPlatformHandleTraits {
    /// Reads the platform handle `input` into `out`, which is the handle itself
    /// in C++. `input` is `None` when the union is null, which is allowed.
    /// Returns false if the union is not valid.
    fn read_platform_handle(
        input: Option<&GpuMemoryBufferPlatformHandle>,
        out: &mut GpuMemoryBufferHandle,
    ) -> bool;
}

/// `StructTraits<GpuMemoryBufferHandleDataView, GpuMemoryBufferHandle>::offset`.
pub fn gpu_memory_buffer_handle_offset(handle: &GpuMemoryBufferHandle) -> u32 {
    handle.offset
}

/// `StructTraits<GpuMemoryBufferHandleDataView, GpuMemoryBufferHandle>::stride`.
pub fn gpu_memory_buffer_handle_stride(handle: &GpuMemoryBufferHandle) -> u32 {
    handle.stride
}

/// `StructTraits<GpuMemoryBufferHandleDataView, GpuMemoryBufferHandle>::platform_handle`.
/// The handle is its own platform handle.
pub fn gpu_memory_buffer_handle_platform_handle(
    handle: &mut GpuMemoryBufferHandle,
) -> &mut GpuMemoryBufferHandle {
    handle
}

/// `StructTraits<GpuMemoryBufferHandleDataView, GpuMemoryBufferHandle>::Read`.
pub fn read_gpu_memory_buffer_handle<P: GpuMemoryBufferPlatformHandleTraits>(
    input: &mojom::GpuMemoryBufferHandle,
    out: &mut GpuMemoryBufferHandle,
) -> bool {
    out.offset = input.offset;
    out.stride = input.stride;
    P::read_platform_handle(input.platform_handle.as_ref(), out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_round_trips() {
        for usage in [
            BufferUsage::GpuRead,
            BufferUsage::Scanout,
            BufferUsage::ScanoutCameraReadWrite,
            BufferUsage::CameraAndCpuReadWrite,
            BufferUsage::ScanoutCpuReadWrite,
            BufferUsage::ScanoutVdaWrite,
            BufferUsage::ProtectedScanout,
            BufferUsage::ProtectedScanoutVdaWrite,
            BufferUsage::GpuReadCpuReadWrite,
            BufferUsage::ScanoutVeaCpuRead,
            BufferUsage::VeaReadCameraAndCpuReadWrite,
            BufferUsage::ScanoutFrontRendering,
        ] {
            assert_eq!(usage, buffer_usage_from_mojom(buffer_usage_to_mojom(usage)));
        }
    }

    #[test]
    fn usage_numbers_match_the_mojom_enum() {
        assert_eq!(0, buffer_usage_to_mojom(BufferUsage::GpuRead) as i32);
        assert_eq!(1, buffer_usage_to_mojom(BufferUsage::Scanout) as i32);
        assert_eq!(
            11,
            buffer_usage_to_mojom(BufferUsage::ScanoutFrontRendering) as i32
        );
    }
}
