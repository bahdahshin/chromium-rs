// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/native_pixmap.h`. `NativePixmap` is an interface with only pure
//! virtual methods, so it is a trait. The platform implementations are not
//! ported.

use components_viz_s1::shared_image_format::SharedImageFormat;
use ui_gfx_s1::geometry::Size;
use ui_gfx_s1::gpu_fence_handle::GpuFenceHandle;
use ui_gfx_s1::native_ui_types::AcceleratedWidget;

use crate::native_pixmap_handle::NativePixmapHandle;

/// A buffer that can be imported into GL for rendering, or exported as
/// dma-buf file descriptors.
///
/// `OverlayPlaneData` is the type of `gfx::OverlayPlaneData`, which is in
/// `ui/gfx/overlay_plane_data.h`. That header is not ported yet, so the
/// implementer names the type.
pub trait NativePixmap {
    /// `gfx::OverlayPlaneData`.
    type OverlayPlaneData;

    fn are_dma_buf_fds_valid(&self) -> bool;
    /// The file descriptor of `plane`, or -1 when there is none.
    fn get_dma_buf_fd(&self, plane: usize) -> i32;
    fn get_dma_buf_pitch(&self, plane: usize) -> u32;
    fn get_dma_buf_offset(&self, plane: usize) -> usize;
    fn get_dma_buf_plane_size(&self, plane: usize) -> usize;
    /// The number of non-interleaved colour planes.
    fn get_number_of_planes(&self) -> usize;
    fn supports_zero_copy_webgpu_import(&self) -> bool;
    /// The format, modifier and size of the buffer.
    fn get_shared_image_format(&self) -> SharedImageFormat;
    fn get_format_modifier(&self) -> u64;
    fn get_buffer_size(&self) -> Size;
    /// An id that is equal for all instances of the same buffer, for their
    /// lifetime. 0 means that no id can be made.
    fn get_unique_id(&self) -> u32;
    /// Sets the overlay plane to switch to at the next page flip, on the
    /// screen of `widget`. `acquire_fence` is waited on before the pixmap is
    /// displayed. Returns false when the plane cannot be scheduled.
    fn schedule_overlay_plane(
        &self,
        widget: AcceleratedWidget,
        overlay_plane_data: &Self::OverlayPlaneData,
        acquire_fence: GpuFenceHandle,
    ) -> bool;
    /// Exports the buffer for sharing across processes. The file descriptors
    /// in the handle belong to the caller.
    fn export_handle(&self) -> NativePixmapHandle;
}
