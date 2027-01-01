// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/public/native_pixmap_usage.h`: how a platform uses a native
//! pixmap buffer, and the sets of uses that `gfx::BufferUsage` corresponded to.

use std::collections::BTreeSet;

/// `ui::NativePixmapUsage`: corresponds to how ui/ozone platforms use a
/// native pixmap buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NativePixmapUsage {
    /// Buffer will be used as scanout buffer.
    Scanout,
    /// Buffer will be used for rendering.
    Rendering,
    /// Buffer will be used as a texture that will be sampled from.
    Texturing,
    /// Buffer is read by CPU and also linear i.e. not tiled.
    CpuRead,
    /// Buffer will be written to by a camera subsystem.
    Camera,
    /// Buffer will be protected i.e. inaccessible to unprivileged users.
    Protected,
    /// Buffer will be written by a video decode accelerator.
    HwVideoDecoder,
    /// Buffer will be read by a video encode accelerator.
    HwVideoEncoder,
    /// Buffer will be read often by the CPU software.
    SwReadOften,
    /// Buffer will be used for front rendering.
    FrontRendering,
}

impl NativePixmapUsage {
    /// `kLastNativePixmapUsage`.
    pub const LAST: NativePixmapUsage = NativePixmapUsage::FrontRendering;
}

/// `ui::NativePixmapUsageSet`: a set of uses, as `base::EnumSet`.
pub type NativePixmapUsageSet = BTreeSet<NativePixmapUsage>;

/// `ui::NativePixmapBufferUsage`: the sets of uses that correspond to
/// `gfx::BufferUsage`. Each C++ constant is a function here.
pub struct NativePixmapBufferUsage;

impl NativePixmapBufferUsage {
    fn set(usages: &[NativePixmapUsage]) -> NativePixmapUsageSet {
        usages.iter().copied().collect()
    }

    pub fn gpu_read() -> NativePixmapUsageSet {
        Self::set(&[NativePixmapUsage::Texturing])
    }

    pub fn scanout() -> NativePixmapUsageSet {
        Self::set(&[
            NativePixmapUsage::Scanout,
            NativePixmapUsage::Texturing,
            NativePixmapUsage::Rendering,
        ])
    }

    pub fn scanout_camera_cpu_read_write() -> NativePixmapUsageSet {
        Self::set(&[
            NativePixmapUsage::Scanout,
            NativePixmapUsage::Texturing,
            NativePixmapUsage::CpuRead,
            NativePixmapUsage::Camera,
        ])
    }

    pub fn camera_cpu_read_write() -> NativePixmapUsageSet {
        Self::set(&[NativePixmapUsage::CpuRead, NativePixmapUsage::Camera])
    }

    pub fn scanout_cpu_read_write() -> NativePixmapUsageSet {
        Self::set(&[
            NativePixmapUsage::Scanout,
            NativePixmapUsage::Texturing,
            NativePixmapUsage::CpuRead,
        ])
    }

    pub fn scanout_vda_write() -> NativePixmapUsageSet {
        Self::set(&[
            NativePixmapUsage::Scanout,
            NativePixmapUsage::Texturing,
            NativePixmapUsage::HwVideoDecoder,
        ])
    }

    pub fn protected_scanout() -> NativePixmapUsageSet {
        Self::set(&[NativePixmapUsage::Scanout, NativePixmapUsage::Protected])
    }

    pub fn protected_scanout_vda_write() -> NativePixmapUsageSet {
        Self::set(&[
            NativePixmapUsage::Scanout,
            NativePixmapUsage::Protected,
            NativePixmapUsage::HwVideoDecoder,
        ])
    }

    pub fn gpu_read_cpu_read_write() -> NativePixmapUsageSet {
        Self::set(&[NativePixmapUsage::Texturing, NativePixmapUsage::CpuRead])
    }

    pub fn scanout_vea_cpu_read() -> NativePixmapUsageSet {
        Self::set(&[
            NativePixmapUsage::Scanout,
            NativePixmapUsage::Texturing,
            NativePixmapUsage::CpuRead,
            NativePixmapUsage::HwVideoEncoder,
        ])
    }

    pub fn vea_read_camera_cpu_read_write() -> NativePixmapUsageSet {
        Self::set(&[
            NativePixmapUsage::Texturing,
            NativePixmapUsage::CpuRead,
            NativePixmapUsage::Camera,
            NativePixmapUsage::HwVideoEncoder,
            NativePixmapUsage::SwReadOften,
        ])
    }

    pub fn scanout_front_rendering() -> NativePixmapUsageSet {
        Self::set(&[
            NativePixmapUsage::Scanout,
            NativePixmapUsage::Texturing,
            NativePixmapUsage::FrontRendering,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_usage_is_front_rendering() {
        assert_eq!(NativePixmapUsage::FrontRendering, NativePixmapUsage::LAST);
        assert!(NativePixmapUsage::Scanout < NativePixmapUsage::LAST);
    }

    #[test]
    fn buffer_usage_sets() {
        let scanout = NativePixmapBufferUsage::scanout();
        assert_eq!(3, scanout.len());
        assert!(scanout.contains(&NativePixmapUsage::Rendering));
        assert_eq!(1, NativePixmapBufferUsage::gpu_read().len());
        assert_eq!(2, NativePixmapBufferUsage::camera_cpu_read_write().len());
        assert_eq!(
            5,
            NativePixmapBufferUsage::vea_read_camera_cpu_read_write().len()
        );
    }
}
