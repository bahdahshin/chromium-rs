// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/gles2_interface.h` and `.cc`.
//!
//! `GLES2Interface` is the client side of the GLES2 API. Its GL entry points
//! come from `gles2_interface_autogen.h`, which no crate has, so they are not
//! ported here. This trait has the methods that the header and the source file
//! define, with the default bodies of the C++ code: a copy is not possible,
//! and the copies give an empty callback.

use std::ffi::c_void;

use gpu_command_buffer_client_s1::client_shared_image::ClientSharedImage;
use gpu_command_buffer_client_s1::sync_token::SyncToken;
use gpu_command_buffer_s1::interface_base::InterfaceBase;
use third_party_api::skia::AlphaType;
use ui_gfx_s2::geometry::rect::Rect;

/// `CopySharedImageSyncCallback`: `base::OnceCallback<gpu::SyncToken()>`. The
/// client calls it when it has finished the access, and it returns a sync
/// token. `None` is the null callback that C++ returns by default.
pub type CopySharedImageSyncCallback = Option<Box<dyn FnOnce() -> SyncToken>>;

/// `gpu::gles2::GLES2Interface`, without the auto-generated GL entry points.
///
/// The origin type `GrSurfaceOrigin` (`GrTypes.h` of Skia) is in no crate, and
/// its values are not needed here. The methods take it as the type parameter
/// `Origin`, which the caller supplies and which is passed through unchanged.
pub trait GLES2Interface: InterfaceBase {
    /// `CanCopySharedImageDirectlyToGLTexture`: whether a copy of a shared
    /// image to a GL texture can be done directly. The default is false.
    #[allow(clippy::too_many_arguments)]
    fn can_copy_shared_image_directly_to_gl_texture(
        &self,
        _is_opaque: bool,
        _shared_image: &ClientSharedImage,
        _dst_target: u32,
        _dst_internal_format: u32,
        _dst_type: u32,
        _dst_level: i32,
        _dst_alpha_type: AlphaType,
    ) -> bool {
        false
    }

    /// `CopySharedImageToGLTextureViaTextureCopy`. The default returns the null
    /// callback.
    #[allow(clippy::too_many_arguments)]
    fn copy_shared_image_to_gl_texture_via_texture_copy<Origin>(
        &mut self,
        _src_rect: &Rect,
        _source_shared_image: &ClientSharedImage,
        _source_sync_token: &SyncToken,
        _dst_target: u32,
        _dst_texture: u32,
        _dst_internal_format: u32,
        _dst_format: u32,
        _dst_type: u32,
        _dst_level: i32,
        _dst_alpha_type: AlphaType,
        _dst_origin: Origin,
    ) -> CopySharedImageSyncCallback {
        None
    }

    /// `CopySharedImageDirectlyToGLTexture`. The default returns the null
    /// callback.
    #[allow(clippy::too_many_arguments)]
    fn copy_shared_image_directly_to_gl_texture<Origin>(
        &mut self,
        _src_rect: &Rect,
        _source_shared_image: &ClientSharedImage,
        _source_sync_token: &SyncToken,
        _is_opaque: bool,
        _dst_target: u32,
        _dst_texture: u32,
        _dst_internal_format: u32,
        _dst_format: u32,
        _dst_type: u32,
        _dst_level: i32,
        _dst_alpha_type: AlphaType,
        _dst_origin: Origin,
    ) -> CopySharedImageSyncCallback {
        None
    }

    /// `FreeSharedMemory(void*)`: does nothing by default. The pointer is only
    /// passed, never read.
    fn free_shared_memory(&mut self, _memory: *mut c_void) {}
}
