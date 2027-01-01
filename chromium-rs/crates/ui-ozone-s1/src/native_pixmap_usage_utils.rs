// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/public/native_pixmap_usage_utils.h` and `.cc`: maps a
//! `gfx::BufferUsage` to the set of `NativePixmapUsage` values, and names a
//! set.

use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gl_s5::native_pixmap_usage::{
    NativePixmapBufferUsage, NativePixmapUsage, NativePixmapUsageSet,
};

/// `BufferUsageToNativePixmapUsage`.
pub fn buffer_usage_to_native_pixmap_usage(usage: BufferUsage) -> NativePixmapUsageSet {
    match usage {
        BufferUsage::GpuRead => NativePixmapBufferUsage::gpu_read(),
        BufferUsage::Scanout => NativePixmapBufferUsage::scanout(),
        BufferUsage::ScanoutCameraReadWrite => {
            NativePixmapBufferUsage::scanout_camera_cpu_read_write()
        }
        BufferUsage::CameraAndCpuReadWrite => NativePixmapBufferUsage::camera_cpu_read_write(),
        BufferUsage::ScanoutCpuReadWrite => NativePixmapBufferUsage::scanout_cpu_read_write(),
        BufferUsage::ScanoutVdaWrite => NativePixmapBufferUsage::scanout_vda_write(),
        BufferUsage::ProtectedScanout => NativePixmapBufferUsage::protected_scanout(),
        BufferUsage::ProtectedScanoutVdaWrite => {
            NativePixmapBufferUsage::protected_scanout_vda_write()
        }
        BufferUsage::GpuReadCpuReadWrite => NativePixmapBufferUsage::gpu_read_cpu_read_write(),
        BufferUsage::ScanoutVeaCpuRead => NativePixmapBufferUsage::scanout_vea_cpu_read(),
        BufferUsage::VeaReadCameraAndCpuReadWrite => {
            NativePixmapBufferUsage::vea_read_camera_cpu_read_write()
        }
        BufferUsage::ScanoutFrontRendering => NativePixmapBufferUsage::scanout_front_rendering(),
    }
}

/// `NativePixmapUsageToString`: the names of the usages in `usage`, joined by
/// `|`, in the order of the C++ table. An empty set gives an empty string.
///
/// # Panics
///
/// Panics if `usage` is not empty and none of its usages is named in the
/// table (the C++ `CHECK(!label.empty())`).
pub fn native_pixmap_usage_to_string(usage: &NativePixmapUsageSet) -> String {
    if usage.is_empty() {
        return String::new();
    }
    const USAGES: [(NativePixmapUsage, &str); 10] = [
        (NativePixmapUsage::Scanout, "Scanout"),
        (NativePixmapUsage::Rendering, "Rendering"),
        (NativePixmapUsage::Texturing, "Texturing"),
        (NativePixmapUsage::CpuRead, "CpuRead"),
        (NativePixmapUsage::Camera, "Camera"),
        (NativePixmapUsage::Protected, "Protected"),
        (NativePixmapUsage::HwVideoDecoder, "HWVideoDecoder"),
        (NativePixmapUsage::HwVideoEncoder, "HWVideoEncoder"),
        (NativePixmapUsage::SwReadOften, "SWReadOften"),
        (NativePixmapUsage::FrontRendering, "FrontRendering"),
    ];
    let mut label = String::new();
    for (value, name) in USAGES {
        if !usage.contains(&value) {
            continue;
        }
        if !label.is_empty() {
            label.push('|');
        }
        label.push_str(name);
    }
    assert!(!label.is_empty(), "usage set has no named usage");
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_set_gives_empty_string() {
        assert_eq!(
            native_pixmap_usage_to_string(&NativePixmapUsageSet::new()),
            ""
        );
    }

    #[test]
    fn names_are_joined_in_table_order() {
        let usage = NativePixmapBufferUsage::scanout();
        assert_eq!(
            native_pixmap_usage_to_string(&usage),
            "Scanout|Rendering|Texturing"
        );
    }

    #[test]
    fn buffer_usage_maps_to_a_set() {
        let usage = buffer_usage_to_native_pixmap_usage(BufferUsage::GpuRead);
        assert_eq!(native_pixmap_usage_to_string(&usage), "Texturing");
    }
}
