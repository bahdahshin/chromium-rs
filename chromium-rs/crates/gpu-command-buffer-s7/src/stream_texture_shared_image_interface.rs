// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/stream_texture_shared_image_interface.h`.
//!
//! The header has only pure virtual methods, so it is a trait. It has no `.cc`,
//! and the implementations are elsewhere. The `base::android` type that
//! `GetAHardwareBuffer()` returns is not ported, so it is an associated type.

use ui_gfx_s2::geometry::rect::Rect;

/// `gpu::StreamTextureSharedImageInterface`: a video stream texture that is
/// shared with the display compositor.
pub trait StreamTextureSharedImageInterface {
    /// `base::android::ScopedHardwareBufferFenceSync`, the buffer that
    /// [`StreamTextureSharedImageInterface::get_a_hardware_buffer`] returns.
    type ScopedHardwareBufferFenceSync;

    /// Releases the underlying resources. This should be called when the image
    /// is no longer valid or the context is lost.
    fn release_resources(&mut self);

    /// `HasTextureOwner()`.
    fn has_texture_owner(&self) -> bool;

    /// Notifies the texture of the overlay decision. When `promotion` is true,
    /// this also sets the bounds of where the overlay is.
    fn notify_overlay_promotion(&mut self, promotion: bool, bounds: &Rect);

    /// Renders the video frame into an overlay plane. Should only be called
    /// after the overlay promotion. Returns true if it could render to the
    /// overlay correctly.
    fn render_to_overlay(&mut self) -> bool;

    /// Provides the buffer backing this image, if it is backed by an
    /// `AHardwareBuffer`. The buffer returned may include a fence that is
    /// signaled when all pending work for the buffer has finished, and it can
    /// then be read safely. The buffer is valid for the lifetime of the object
    /// returned. `None` is the null pointer of the C++.
    fn get_a_hardware_buffer(&mut self) -> Option<Box<Self::ScopedHardwareBufferFenceSync>>;
}
