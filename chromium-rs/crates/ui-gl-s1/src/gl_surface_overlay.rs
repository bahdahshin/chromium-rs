// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_surface_overlay.h` and `.cc`: the properties of an overlay plane,
//! kept until it is scheduled.
//!
//! `gfx::OverlayPlaneData` is in `ui/gfx/overlay_plane_data.h`, which is not
//! ported. The pixmap trait names it as its associated type, and the
//! [`OverlayPlaneDataFields`] trait gives the two fields this file reads.

use std::rc::Rc;

use ui_gfx_s1::gpu_fence_handle::GpuFenceHandle;
use ui_gfx_s1::native_ui_types::AcceleratedWidget;
use ui_gfx_s2::native_pixmap::NativePixmap;
use ui_gfx_s4::overlay_type::OverlayType;

/// The fields of `gfx::OverlayPlaneData` that this file reads.
pub trait OverlayPlaneDataFields {
    /// `z_order`.
    fn z_order(&self) -> i32;
    /// `overlay_type`.
    fn overlay_type(&self) -> OverlayType;
}

/// Holds an overlay plane until it is scheduled with
/// [`GlSurfaceOverlay::schedule_overlay_plane`].
pub struct GlSurfaceOverlay<P: NativePixmap>
where
    P::OverlayPlaneData: OverlayPlaneDataFields,
{
    pixmap: Rc<P>,
    gpu_fence: GpuFenceHandle,
    overlay_plane_data: P::OverlayPlaneData,
}

impl<P: NativePixmap> GlSurfaceOverlay<P>
where
    P::OverlayPlaneData: OverlayPlaneDataFields,
{
    /// `GLSurfaceOverlay(scoped_refptr<NativePixmap>, GpuFenceHandle,
    /// const OverlayPlaneData&)`.
    pub fn new(
        pixmap: Rc<P>,
        gpu_fence: GpuFenceHandle,
        overlay_plane_data: P::OverlayPlaneData,
    ) -> Self {
        Self {
            pixmap,
            gpu_fence,
            overlay_plane_data,
        }
    }

    /// Schedules the image as an overlay plane to be shown at swap time for
    /// `widget`. The fence is handed to the pixmap, so this should be called at
    /// most once. Later calls pass an empty fence.
    pub fn schedule_overlay_plane(&mut self, widget: AcceleratedWidget) -> bool {
        let fence = std::mem::take(&mut self.gpu_fence);
        self.pixmap
            .schedule_overlay_plane(widget, &self.overlay_plane_data, fence)
    }

    pub fn gpu_fence(&self) -> &GpuFenceHandle {
        &self.gpu_fence
    }

    pub fn z_order(&self) -> i32 {
        self.overlay_plane_data.z_order()
    }

    pub fn overlay_type(&self) -> OverlayType {
        self.overlay_plane_data.overlay_type()
    }
}
