// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gfx::BufferUsageToString`. From `ui/gfx/buffer_usage_util.h` and `.cc`.

use ui_gfx_s1::buffer_types::BufferUsage;

/// `gfx::BufferUsageToString`: the name of the usage, as in the C++ enum. The
/// C++ text "Invalid Usage" is for values outside the enum, which a Rust enum
/// cannot hold.
pub fn buffer_usage_to_string(usage: BufferUsage) -> &'static str {
    match usage {
        BufferUsage::GpuRead => "GPU_READ",
        BufferUsage::Scanout => "SCANOUT",
        BufferUsage::ScanoutCameraReadWrite => "SCANOUT_CAMERA_READ_WRITE",
        BufferUsage::CameraAndCpuReadWrite => "CAMERA_AND_CPU_READ_WRITE",
        BufferUsage::ScanoutCpuReadWrite => "SCANOUT_CPU_READ_WRITE",
        BufferUsage::ScanoutVdaWrite => "SCANOUT_VDA_WRITE",
        BufferUsage::ProtectedScanout => "PROTECTED_SCANOUT",
        BufferUsage::ProtectedScanoutVdaWrite => "PROTECTED_SCANOUT_VDA_WRITE",
        BufferUsage::GpuReadCpuReadWrite => "GPU_READ_CPU_READ_WRITE",
        BufferUsage::ScanoutVeaCpuRead => "SCANOUT_VEA_CPU_READ",
        BufferUsage::VeaReadCameraAndCpuReadWrite => "VEA_READ_CAMERA_AND_CPU_READ_WRITE",
        BufferUsage::ScanoutFrontRendering => "SCANOUT_FRONT_RENDERING",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_cpp_text() {
        assert_eq!(buffer_usage_to_string(BufferUsage::GpuRead), "GPU_READ");
        assert_eq!(
            buffer_usage_to_string(BufferUsage::VeaReadCameraAndCpuReadWrite),
            "VEA_READ_CAMERA_AND_CPU_READ_WRITE"
        );
        assert_eq!(
            buffer_usage_to_string(BufferUsage::ScanoutFrontRendering),
            "SCANOUT_FRONT_RENDERING"
        );
    }
}
