// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::OverlayPlane`: an image, its fence and the data of an overlay plane.

use std::rc::Rc;

use ui_gfx_s2::gpu_fence::GpuFence;
use ui_gfx_s4::overlay_plane_data::OverlayPlaneData;

/// `ui::OverlayPlane`. `pixmap` is `scoped_refptr<gfx::NativePixmap>`, which
/// is `None` when the C++ pointer is null.
pub struct OverlayPlane<P: ?Sized> {
    /// Image to be presented by the overlay.
    pub pixmap: Option<Rc<P>>,
    /// Fence which when signaled marks that writes to `pixmap` have completed.
    pub gpu_fence: Option<Box<GpuFence>>,
    /// Specifies necessary data about this overlay plane.
    pub overlay_plane_data: OverlayPlaneData,
}

impl<P: ?Sized> Default for OverlayPlane<P> {
    /// `OverlayPlane()`.
    fn default() -> Self {
        Self::new()
    }
}

impl<P: ?Sized> OverlayPlane<P> {
    /// Creates a plane with no pixmap, no fence and default data.
    pub fn new() -> Self {
        Self {
            pixmap: None,
            gpu_fence: None,
            overlay_plane_data: OverlayPlaneData::default(),
        }
    }

    /// `OverlayPlane(pixmap, gpu_fence, overlay_plane_data)`.
    pub fn with_parts(
        pixmap: Option<Rc<P>>,
        gpu_fence: Option<Box<GpuFence>>,
        overlay_plane_data: OverlayPlaneData,
    ) -> Self {
        Self {
            pixmap,
            gpu_fence,
            overlay_plane_data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_has_no_pixmap_or_fence() {
        let plane = OverlayPlane::<u8>::new();
        assert!(plane.pixmap.is_none());
        assert!(plane.gpu_fence.is_none());
    }

    #[test]
    fn with_parts_keeps_the_pixmap_and_the_fence() {
        let fence = GpuFence::new(ui_gfx_s1::gpu_fence_handle::GpuFenceHandle::default());
        let plane = OverlayPlane::with_parts(
            Some(Rc::new(7_u8)),
            Some(Box::new(fence)),
            OverlayPlaneData::default(),
        );
        assert_eq!(plane.pixmap.as_deref(), Some(&7));
        assert!(plane.gpu_fence.is_some());
    }
}
