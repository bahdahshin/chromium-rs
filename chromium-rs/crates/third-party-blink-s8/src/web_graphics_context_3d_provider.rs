// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/web_graphics_context_3d_provider.h`.
//!
//! The header is an interface: every method of `WebGraphicsContext3DProvider`
//! is pure virtual. The GPU types that its methods return (`gpu::InterfaceBase`,
//! `gpu::gles2::GLES2Interface`, `gpu::raster::RasterInterface`, and so on) have
//! no port in any crate, so they are associated types of the trait. The
//! methods return `None` where the C++ returns a null pointer.
//!
//! `base::RepeatingClosure` and `base::RepeatingCallback` are `Box<dyn FnMut>`.

/// `blink::AntialiasingMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AntialiasingMode {
    #[default]
    Unspecified = 0,
    None = 1,
    MsaaImplicitResolve = 2,
    MsaaExplicitResolve = 3,
}

/// `blink::WebglPreferences`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebglPreferences {
    pub anti_aliasing_mode: AntialiasingMode,
    pub msaa_sample_count: u32,
    pub eqaa_storage_sample_count: u32,
    pub max_active_webgl_contexts: u32,
    pub max_active_webgl_contexts_on_worker: u32,
}

impl Default for WebglPreferences {
    /// The default member initializers of the struct.
    fn default() -> Self {
        Self {
            anti_aliasing_mode: AntialiasingMode::Unspecified,
            msaa_sample_count: 4,
            eqaa_storage_sample_count: 4,
            max_active_webgl_contexts: 0,
            max_active_webgl_contexts_on_worker: 0,
        }
    }
}

/// `base::RepeatingCallback<void(const char* msg, int32_t id)>`. The message
/// is a C string in the C++, so it is kept as bytes here.
pub type ErrorMessageCallback = Box<dyn FnMut(&[u8], i32)>;

/// `blink::WebGraphicsContext3DProvider`.
pub trait WebGraphicsContext3DProvider {
    /// `gpu::InterfaceBase`.
    type InterfaceBase: ?Sized;
    /// `gpu::gles2::GLES2Interface`.
    type GLES2Interface: ?Sized;
    /// `gpu::raster::RasterInterface`.
    type RasterInterface: ?Sized;
    /// `gpu::webgpu::WebGPUInterface`.
    type WebGPUInterface: ?Sized;
    /// `gpu::ContextSupport`.
    type ContextSupport: ?Sized;
    /// `gpu::Capabilities`.
    type Capabilities: ?Sized;
    /// `gpu::GpuFeatureInfo`.
    type GpuFeatureInfo: ?Sized;
    /// `cc::ImageDecodeCache`.
    type ImageDecodeCache: ?Sized;
    /// `gpu::SharedImageInterface`.
    type SharedImageInterface: ?Sized;
    /// `viz::RasterContextProvider`.
    type RasterContextProvider: ?Sized;

    /// `InterfaceBase()`.
    fn interface_base(&mut self) -> Option<&mut Self::InterfaceBase>;
    /// `ContextGL()`.
    fn context_gl(&mut self) -> Option<&mut Self::GLES2Interface>;
    /// `RasterInterface()`.
    fn raster_interface(&mut self) -> Option<&mut Self::RasterInterface>;
    /// `WebGPUInterface()`.
    fn webgpu_interface(&mut self) -> Option<&mut Self::WebGPUInterface>;
    /// `ContextSupport()`.
    fn context_support(&mut self) -> Option<&mut Self::ContextSupport>;
    /// `IsContextLost()`: has the GPU driver lost this context?
    fn is_context_lost(&mut self) -> bool;
    /// `BindToCurrentSequence()`.
    fn bind_to_current_sequence(&mut self) -> bool;
    /// `GetCapabilities()`.
    fn get_capabilities(&self) -> &Self::Capabilities;
    /// `GetGpuFeatureInfo()`.
    fn get_gpu_feature_info(&self) -> &Self::GpuFeatureInfo;
    /// `GetWebglPreferences()`.
    fn get_webgl_preferences(&self) -> &WebglPreferences;
    /// `SetLostContextCallback(base::RepeatingClosure)`.
    fn set_lost_context_callback(&mut self, callback: Box<dyn FnMut()>);
    /// `SetErrorMessageCallback(base::RepeatingCallback<void(const char*, int32_t)>)`.
    fn set_error_message_callback(&mut self, callback: ErrorMessageCallback);
    /// `ImageDecodeCache()`.
    fn image_decode_cache(&mut self) -> Option<&mut Self::ImageDecodeCache>;
    /// `SharedImageInterface()`.
    fn shared_image_interface(&mut self) -> Option<&mut Self::SharedImageInterface>;
    /// `RasterContextProvider()`, a `const` method.
    fn raster_context_provider(&self) -> Option<&Self::RasterContextProvider>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webgl_preferences_have_the_default_initializers() {
        let prefs = WebglPreferences::default();
        assert_eq!(AntialiasingMode::Unspecified, prefs.anti_aliasing_mode);
        assert_eq!(4, prefs.msaa_sample_count);
        assert_eq!(4, prefs.eqaa_storage_sample_count);
        assert_eq!(0, prefs.max_active_webgl_contexts);
        assert_eq!(0, prefs.max_active_webgl_contexts_on_worker);
    }

    #[test]
    fn antialiasing_modes_keep_the_order_of_the_enum() {
        assert_eq!(0, AntialiasingMode::Unspecified as i32);
        assert_eq!(1, AntialiasingMode::None as i32);
        assert_eq!(2, AntialiasingMode::MsaaImplicitResolve as i32);
        assert_eq!(3, AntialiasingMode::MsaaExplicitResolve as i32);
    }
}
