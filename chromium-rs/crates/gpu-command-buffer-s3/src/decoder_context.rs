// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/decoder_context.h`, in `gpu`.
//!
//! The interface that the raster and GLES2 decoders implement. The C++ class
//! derives from `AsyncAPIInterface`, so the trait has it as a supertrait.
//!
//! The decoder's own types are not ported yet: the feature info, context
//! group, error state, texture and outputter are associated types for the
//! implementer. The GL context and surface come from `ui-gl`. A null pointer
//! in C++ is `None` here.

use crate::async_api_interface::AsyncAPIInterface;
use crate::capabilities::{Capabilities, GLCapabilities};
use crate::gpu_fence_manager::GpuFenceManager;
use gpu_command_buffer_s1::constants::error::ContextLostReason;
use ui_gl_s1::gl_context::GlContext;
use ui_gl_s2::gl_surface::GlSurface;

/// `gpu::DecoderContext`: the interface of a decoder that is called by the
/// command buffer stub.
pub trait DecoderContext: AsyncAPIInterface {
    /// `gpu::gles2::FeatureInfo`.
    type FeatureInfo;
    /// `gpu::gles2::ContextGroup`.
    type ContextGroup;
    /// `gpu::gles2::ErrorState`.
    type ErrorState;
    /// `gpu::gles2::Texture`.
    type Texture;
    /// `gpu::gles2::Outputter`.
    type Outputter;

    /// `Destroy(have_context)`: destroys the graphics context.
    fn destroy(&mut self, have_context: bool);

    /// `GetCapabilities()`.
    fn get_capabilities(&mut self) -> Capabilities;

    /// `GetGLCapabilities()`.
    fn get_gl_capabilities(&mut self) -> GLCapabilities;

    /// `GetFeatureInfo()`.
    fn get_feature_info(&self) -> Option<&Self::FeatureInfo>;

    /// `GetGLContext()`: the associated GL context.
    fn get_gl_context(&mut self) -> Option<&mut GlContext>;

    /// `GetGLSurface()`: the associated GL surface.
    fn get_gl_surface(&mut self) -> Option<&mut dyn GlSurface>;

    /// `MakeCurrent()`: makes this decoder's GL context current.
    fn make_current(&mut self) -> bool;

    /// `MarkContextLost(reason)`: loses this context.
    fn mark_context_lost(&mut self, reason: ContextLostReason);

    /// `WasContextLost()`: true if the context was lost by GL_ARB_robustness,
    /// by a forced context loss, or by a command buffer parse error.
    fn was_context_lost(&self) -> bool;

    /// `WasContextLostByRobustnessExtension()`.
    fn was_context_lost_by_robustness_extension(&self) -> bool;

    /// `CheckResetStatus()`: updates the context lost state, and returns true if
    /// the context is lost.
    fn check_reset_status(&mut self) -> bool;

    /// `SetQueryCallback(query_client_id, callback)`: calls `callback` when the
    /// query is complete. If the query is invalid, it is called immediately.
    fn set_query_callback(&mut self, query_client_id: u32, callback: Box<dyn FnOnce()>);

    /// `CancelAllQueries()`: cancels and clears all callbacks in progress.
    fn cancel_all_queries(&mut self);

    /// `GetGpuFenceManager()`: the GpuFenceManager of this context.
    fn get_gpu_fence_manager(&mut self) -> &mut GpuFenceManager;

    /// `HasPendingQueries()`: false if there are no pending queries.
    fn has_pending_queries(&self) -> bool;

    /// `ProcessPendingQueries(did_finish)`.
    fn process_pending_queries(&mut self, did_finish: bool);

    /// `HasMoreIdleWork()`: false if there is no idle work to be made.
    fn has_more_idle_work(&self) -> bool;

    /// `PerformIdleWork()`.
    fn perform_idle_work(&mut self);

    /// `HasPollingWork()`: whether there is state that needs to be polled.
    fn has_polling_work(&self) -> bool;

    /// `PerformPollingWork()`.
    fn perform_polling_work(&mut self);

    /// `GetContextGroup()`. Only functional for GLES2 decoders.
    fn get_context_group(&mut self) -> Option<&mut Self::ContextGroup>;

    /// `GetErrorState()`. Only functional for GLES2 decoders.
    fn get_error_state(&mut self) -> Option<&mut Self::ErrorState>;

    /// `BindFramebuffer(target, service_id)`: binds the framebuffer and performs
    /// any workarounds needed.
    fn bind_framebuffer(&self, target: u32, service_id: u32);

    /// `IsCompressedTextureFormat(format)`.
    fn is_compressed_texture_format(&mut self, format: u32) -> bool;

    /// `ClearLevel(texture, target, level, format, type, xoffset, yoffset,
    /// width, height)`: clears a level sub area of a 2D texture. Returns false
    /// if a GL error should be generated.
    #[allow(clippy::too_many_arguments)]
    fn clear_level(
        &mut self,
        texture: &mut Self::Texture,
        target: u32,
        level: i32,
        format: u32,
        type_: u32,
        xoffset: i32,
        yoffset: i32,
        width: i32,
        height: i32,
    ) -> bool;

    /// `ClearCompressedTextureLevel(texture, target, level, format, width,
    /// height)`: clears a level sub area of a compressed 2D texture. Returns
    /// false if a GL error should be generated.
    fn clear_compressed_texture_level(
        &mut self,
        texture: &mut Self::Texture,
        target: u32,
        level: i32,
        format: u32,
        width: i32,
        height: i32,
    ) -> bool;

    /// `ClearCompressedTextureLevel3D(texture, target, level, format, width,
    /// height, depth)`: clears a level sub area of a compressed 3D texture.
    /// Returns false if a GL error should be generated.
    #[allow(clippy::too_many_arguments)]
    fn clear_compressed_texture_level_3d(
        &mut self,
        texture: &mut Self::Texture,
        target: u32,
        level: i32,
        format: u32,
        width: i32,
        height: i32,
        depth: i32,
    ) -> bool;

    /// `ClearLevel3D(texture, target, level, format, type, width, height,
    /// depth)`: clears a level of a 3D texture. Returns false if a GL error
    /// should be generated.
    #[allow(clippy::too_many_arguments)]
    fn clear_level_3d(
        &mut self,
        texture: &mut Self::Texture,
        target: u32,
        level: i32,
        format: u32,
        type_: u32,
        width: i32,
        height: i32,
        depth: i32,
    ) -> bool;

    /// `SetLogCommands(log_commands)`: true to log every command.
    fn set_log_commands(&mut self, log_commands: bool);

    /// `outputter()`: used by GpuTracer.
    fn outputter(&self) -> Option<&Self::Outputter>;

    /// `GetRasterDecoderId()`: the ID of a RasterDecoder. A negative number
    /// for other implementations.
    fn get_raster_decoder_id(&self) -> i32;
}
