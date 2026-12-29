// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/init/create_gr_gl_interface.h` and `.cc`: the GL function table that
//! Skia uses, built from the current GL bindings.
//!
//! The C++ function builds a `GrGLInterface`, a Skia struct of typed function
//! pointers. Skia is not in `third-party-api`, so the typed pointers are not
//! here. [`create_gr_gl_interface`] makes the decisions that the C++ makes for
//! each entry: whether the driver has the function, which wrappers the entry
//! gets, which extensions are blocked, and which emulations are used. The
//! result is a [`GrGlInterface`] that records those decisions. A Skia binding
//! turns each [`BoundFunction`] into the typed pointer.
//!
//! The emulation of GL sync objects through `EGL_KHR_fence_sync` is ported
//! with the EGL calls of [`EglDisplayApi`].
//!
//! The progress reporter wrapper and the flush on Apple platforms are not
//! here. The progress reporter is a caller concern, and the flush is only on
//! macOS. The histograms `Gpu.GrCompileShaderUs` and `Gpu.GrLinkProgramUs` of
//! the timed wrappers are not recorded here either: the caller that makes the
//! typed pointers for [`Wrapper::TimedCompileShader`] and
//! [`Wrapper::TimedLinkProgram`] must record them. The `Droppable` test hook
//! is recorded in [`BindTraits::droppable`]; the caller checks
//! `HasInitializedNullDrawGLBindings()`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use ui_gl_s1::gl_version_info::GlVersionInfo;

use crate::gl_display_egl_api::{EglDisplayApi, EglExtension, EglInt, EglSync};
use crate::gl_display_egl_api::{EGL_CONDITION_SATISFIED, EGL_TIMEOUT_EXPIRED, EGL_TRUE};
use crate::gl_display_egl_api::{EGL_FOREVER_KHR, EGL_SYNC_FLUSH_COMMANDS_BIT};

// GL enums, from gl2.h, gl2ext.h and the ANGLE headers.
const GL_VERSION: u32 = 0x1F02;
const GL_SHADING_LANGUAGE_VERSION: u32 = 0x8B8C;
const GL_FALSE: u32 = 0;
const GL_SYNC_FLUSH_COMMANDS_BIT: u32 = 0x0000_0001;
const GL_SYNC_GPU_COMMANDS_COMPLETE: u32 = 0x9117;
const GL_CONDITION_SATISFIED: u32 = 0x911C;
const GL_TIMEOUT_EXPIRED: u32 = 0x911B;
const GL_WAIT_FAILED: u32 = 0x911D;
const GL_TIMEOUT_IGNORED: u64 = 0xFFFF_FFFF_FFFF_FFFF;
/// `EGL_SYNC_GLOBAL_FENCE_ANGLE`, from the ANGLE header. The value is not
/// checked against that header here.
const EGL_SYNC_GLOBAL_FENCE_ANGLE: EglInt = 0x33AF;

/// `GrGLStandard`. Chromium uses OpenGL ES here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrGlStandard {
    /// `kGL_GrGLStandard`.
    Gl,
    /// `kGLES_GrGLStandard`.
    Gles,
}

/// The driver's function table, `gl::ProcsGL`. The caller answers whether the
/// driver has a function. The name is the one of the C++ `gl<name>Fn` field,
/// without the `gl` prefix: `ActiveTexture` for `glActiveTexture`, and
/// `BindVertexArrayOES` for `glBindVertexArrayOES`.
pub trait GlDriverProcs {
    /// `gl-><name>Fn != nullptr`, with the name as above.
    fn is_loaded(&self, chrome_name: &str) -> bool;
}

/// The wrappers that one entry gets. These are the template arguments of the
/// C++ `BindWithTraits`: `Droppable` and `Slow`. `NeedFlushOnMac` is `void` off
/// macOS, so it is never set here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BindTraits {
    /// The call is dropped when the null draw bindings are set up for a test.
    pub droppable: bool,
    /// The call is wrapped with a progress reporter.
    pub slow: bool,
}

const PLAIN: BindTraits = BindTraits {
    droppable: false,
    slow: false,
};
const DROPPABLE: BindTraits = BindTraits {
    droppable: true,
    slow: false,
};
const SLOW: BindTraits = BindTraits {
    droppable: false,
    slow: true,
};

/// One `BIND` or `BIND_EXTENSION` line: the Skia name, the GL name and the
/// wrappers.
#[derive(Clone, Copy, Debug)]
struct Binding {
    skia: &'static str,
    chrome: &'static str,
    traits: BindTraits,
}

const fn bind(skia: &'static str, chrome: &'static str, traits: BindTraits) -> Binding {
    Binding {
        skia,
        chrome,
        traits,
    }
}

/// Every `BIND` and `BIND_EXTENSION` line of `CreateGrGLInterface` that is not
/// commented out, in the order of the C++.
const BINDINGS: &[Binding] = &[
    bind("ActiveTexture", "ActiveTexture", PLAIN),
    bind("AttachShader", "AttachShader", PLAIN),
    bind("BindAttribLocation", "BindAttribLocation", PLAIN),
    bind("BindBuffer", "BindBuffer", PLAIN),
    bind("BindFragDataLocation", "BindFragDataLocation", PLAIN),
    bind("BindUniformLocation", "BindUniformLocationCHROMIUM", PLAIN),
    bind("BeginQuery", "BeginQuery", PLAIN),
    bind("BindSampler", "BindSampler", PLAIN),
    bind("BindTexture", "BindTexture", PLAIN),
    bind("BlendBarrier", "BlendBarrierKHR", PLAIN),
    bind("BlendColor", "BlendColor", PLAIN),
    bind("BlendEquation", "BlendEquation", PLAIN),
    bind("BlendFunc", "BlendFunc", PLAIN),
    bind("BufferData", "BufferData", PLAIN),
    bind("BufferSubData", "BufferSubData", PLAIN),
    bind("Clear", "Clear", DROPPABLE),
    bind("ClearColor", "ClearColor", PLAIN),
    bind("ClearStencil", "ClearStencil", PLAIN),
    bind("ClearTexImage", "ClearTexImage", PLAIN),
    bind("ClearTexSubImage", "ClearTexSubImage", PLAIN),
    bind("ColorMask", "ColorMask", PLAIN),
    bind("CompressedTexImage2D", "CompressedTexImage2D", SLOW),
    bind("CompressedTexSubImage2D", "CompressedTexSubImage2D", SLOW),
    bind("CopyBufferSubData", "CopyBufferSubData", PLAIN),
    bind("CopyTexSubImage2D", "CopyTexSubImage2D", SLOW),
    bind("CreateProgram", "CreateProgram", PLAIN),
    bind("CreateShader", "CreateShader", PLAIN),
    bind("CullFace", "CullFace", PLAIN),
    bind("DeleteBuffers", "DeleteBuffersARB", SLOW),
    bind("DeleteProgram", "DeleteProgram", SLOW),
    bind("DeleteQueries", "DeleteQueries", PLAIN),
    bind("DeleteSamplers", "DeleteSamplers", PLAIN),
    bind("DeleteShader", "DeleteShader", SLOW),
    bind("DeleteTextures", "DeleteTextures", SLOW),
    bind("DepthMask", "DepthMask", PLAIN),
    bind("Disable", "Disable", PLAIN),
    bind(
        "DisableVertexAttribArray",
        "DisableVertexAttribArray",
        PLAIN,
    ),
    bind("DiscardFramebuffer", "DiscardFramebufferEXT", PLAIN),
    bind("DrawArrays", "DrawArrays", DROPPABLE),
    bind("DrawBuffer", "DrawBuffer", PLAIN),
    bind("DrawBuffers", "DrawBuffersARB", PLAIN),
    bind("DrawElements", "DrawElements", DROPPABLE),
    bind("DrawArraysInstanced", "DrawArraysInstancedANGLE", DROPPABLE),
    bind(
        "DrawArraysInstancedBaseInstance",
        "DrawArraysInstancedBaseInstanceANGLE",
        DROPPABLE,
    ),
    bind(
        "MultiDrawArraysInstancedBaseInstance",
        "MultiDrawArraysInstancedBaseInstanceANGLE",
        DROPPABLE,
    ),
    bind(
        "DrawElementsInstanced",
        "DrawElementsInstancedANGLE",
        DROPPABLE,
    ),
    bind(
        "DrawElementsInstancedBaseVertexBaseInstance",
        "DrawElementsInstancedBaseVertexBaseInstanceANGLE",
        DROPPABLE,
    ),
    bind(
        "MultiDrawElementsInstancedBaseVertexBaseInstance",
        "MultiDrawElementsInstancedBaseVertexBaseInstanceANGLE",
        DROPPABLE,
    ),
    bind("DrawRangeElements", "DrawRangeElements", DROPPABLE),
    bind("Enable", "Enable", PLAIN),
    bind("EnableVertexAttribArray", "EnableVertexAttribArray", PLAIN),
    bind("EndQuery", "EndQuery", PLAIN),
    bind("Finish", "Finish", SLOW),
    bind("Flush", "Flush", SLOW),
    bind("FrontFace", "FrontFace", PLAIN),
    bind("GenBuffers", "GenBuffersARB", PLAIN),
    bind("GetBufferParameteriv", "GetBufferParameteriv", PLAIN),
    bind("GetError", "GetError", PLAIN),
    bind("GetFloatv", "GetFloatv", PLAIN),
    bind("GetIntegerv", "GetIntegerv", PLAIN),
    bind("GetQueryObjectuiv", "GetQueryObjectuiv", PLAIN),
    bind("GetQueryObjecti64v", "GetQueryObjecti64v", PLAIN),
    bind("GetQueryObjectui64v", "GetQueryObjectui64v", PLAIN),
    bind("QueryCounter", "QueryCounter", PLAIN),
    bind("GetQueryiv", "GetQueryiv", PLAIN),
    bind("GetProgramBinary", "GetProgramBinary", PLAIN),
    bind("GetProgramInfoLog", "GetProgramInfoLog", PLAIN),
    bind("GetProgramiv", "GetProgramiv", PLAIN),
    bind("GetShaderInfoLog", "GetShaderInfoLog", PLAIN),
    bind("GetShaderiv", "GetShaderiv", PLAIN),
    bind("GetStringi", "GetStringi", PLAIN),
    bind(
        "GetShaderPrecisionFormat",
        "GetShaderPrecisionFormat",
        PLAIN,
    ),
    bind("GenQueries", "GenQueries", PLAIN),
    bind("GenSamplers", "GenSamplers", PLAIN),
    bind("GenTextures", "GenTextures", PLAIN),
    bind("GetUniformLocation", "GetUniformLocation", PLAIN),
    bind("IsTexture", "IsTexture", PLAIN),
    bind("LineWidth", "LineWidth", PLAIN),
    bind("MapBuffer", "MapBuffer", PLAIN),
    bind("PatchParameteri", "PatchParameteriOES", PLAIN),
    bind("PixelStorei", "PixelStorei", PLAIN),
    bind("PolygonMode", "PolygonMode", PLAIN),
    bind("ProgramParameteri", "ProgramParameteri", PLAIN),
    bind("ReadBuffer", "ReadBuffer", PLAIN),
    bind("ReadPixels", "ReadPixels", PLAIN),
    bind("SamplerParameterf", "SamplerParameterf", PLAIN),
    bind("SamplerParameteri", "SamplerParameteri", PLAIN),
    bind("SamplerParameteriv", "SamplerParameteriv", PLAIN),
    bind("Scissor", "Scissor", PLAIN),
    bind("ShaderSource", "ShaderSource", PLAIN),
    bind("StencilFunc", "StencilFunc", PLAIN),
    bind("StencilFuncSeparate", "StencilFuncSeparate", PLAIN),
    bind("StencilMask", "StencilMask", PLAIN),
    bind("StencilMaskSeparate", "StencilMaskSeparate", PLAIN),
    bind("StencilOp", "StencilOp", PLAIN),
    bind("StencilOpSeparate", "StencilOpSeparate", PLAIN),
    bind("TexBuffer", "TexBufferOES", PLAIN),
    bind("TexBufferRange", "TexBufferRangeOES", PLAIN),
    bind("TexImage2D", "TexImage2D", SLOW),
    bind("TexParameterf", "TexParameterf", PLAIN),
    bind("TexParameterfv", "TexParameterfv", PLAIN),
    bind("TexParameteri", "TexParameteri", PLAIN),
    bind("TexParameteriv", "TexParameteriv", PLAIN),
    bind("TexStorage2D", "TexStorage2DEXT", SLOW),
    bind("TexSubImage2D", "TexSubImage2D", SLOW),
    bind("Uniform1f", "Uniform1f", PLAIN),
    bind("Uniform1i", "Uniform1i", PLAIN),
    bind("Uniform1fv", "Uniform1fv", PLAIN),
    bind("Uniform1iv", "Uniform1iv", PLAIN),
    bind("Uniform2f", "Uniform2f", PLAIN),
    bind("Uniform2i", "Uniform2i", PLAIN),
    bind("Uniform2fv", "Uniform2fv", PLAIN),
    bind("Uniform2iv", "Uniform2iv", PLAIN),
    bind("Uniform3f", "Uniform3f", PLAIN),
    bind("Uniform3i", "Uniform3i", PLAIN),
    bind("Uniform3fv", "Uniform3fv", PLAIN),
    bind("Uniform3iv", "Uniform3iv", PLAIN),
    bind("Uniform4f", "Uniform4f", PLAIN),
    bind("Uniform4i", "Uniform4i", PLAIN),
    bind("Uniform4fv", "Uniform4fv", PLAIN),
    bind("Uniform4iv", "Uniform4iv", PLAIN),
    bind("UniformMatrix2fv", "UniformMatrix2fv", PLAIN),
    bind("UniformMatrix3fv", "UniformMatrix3fv", PLAIN),
    bind("UniformMatrix4fv", "UniformMatrix4fv", PLAIN),
    bind("UnmapBuffer", "UnmapBuffer", PLAIN),
    bind("UseProgram", "UseProgram", PLAIN),
    bind("VertexAttrib1f", "VertexAttrib1f", PLAIN),
    bind("VertexAttrib2fv", "VertexAttrib2fv", PLAIN),
    bind("VertexAttrib3fv", "VertexAttrib3fv", PLAIN),
    bind("VertexAttrib4fv", "VertexAttrib4fv", PLAIN),
    bind("VertexAttribDivisor", "VertexAttribDivisorANGLE", PLAIN),
    bind("VertexAttribIPointer", "VertexAttribIPointer", PLAIN),
    bind("VertexAttribPointer", "VertexAttribPointer", PLAIN),
    bind("Viewport", "Viewport", PLAIN),
    bind(
        "BindFragDataLocationIndexed",
        "BindFragDataLocationIndexed",
        PLAIN,
    ),
    bind("BindVertexArray", "BindVertexArrayOES", PLAIN),
    bind("GenVertexArrays", "GenVertexArraysOES", PLAIN),
    bind("DeleteVertexArrays", "DeleteVertexArraysOES", PLAIN),
    bind("MapBufferRange", "MapBufferRange", PLAIN),
    bind("FlushMappedBufferRange", "FlushMappedBufferRange", PLAIN),
    bind("GenerateMipmap", "GenerateMipmapEXT", PLAIN),
    bind("GenFramebuffers", "GenFramebuffersEXT", PLAIN),
    bind(
        "GetFramebufferAttachmentParameteriv",
        "GetFramebufferAttachmentParameterivEXT",
        PLAIN,
    ),
    bind(
        "GetRenderbufferParameteriv",
        "GetRenderbufferParameterivEXT",
        PLAIN,
    ),
    bind("BindFramebuffer", "BindFramebufferEXT", SLOW),
    bind("FramebufferTexture2D", "FramebufferTexture2DEXT", PLAIN),
    bind("CheckFramebufferStatus", "CheckFramebufferStatusEXT", PLAIN),
    bind("DeleteFramebuffers", "DeleteFramebuffersEXT", SLOW),
    bind("RenderbufferStorage", "RenderbufferStorageEXT", PLAIN),
    bind("GenRenderbuffers", "GenRenderbuffersEXT", PLAIN),
    bind("DeleteRenderbuffers", "DeleteRenderbuffersEXT", PLAIN),
    bind(
        "FramebufferRenderbuffer",
        "FramebufferRenderbufferEXT",
        PLAIN,
    ),
    bind("BindRenderbuffer", "BindRenderbufferEXT", PLAIN),
    bind(
        "RenderbufferStorageMultisample",
        "RenderbufferStorageMultisample",
        PLAIN,
    ),
    bind(
        "FramebufferTexture2DMultisample",
        "FramebufferTexture2DMultisampleEXT",
        PLAIN,
    ),
    bind(
        "RenderbufferStorageMultisampleES2EXT",
        "RenderbufferStorageMultisampleEXT",
        PLAIN,
    ),
    bind("BlitFramebuffer", "BlitFramebuffer", PLAIN),
    bind("InsertEventMarker", "InsertEventMarkerEXT", PLAIN),
    bind("PushGroupMarker", "PushGroupMarkerEXT", PLAIN),
    bind("PopGroupMarker", "PopGroupMarkerEXT", PLAIN),
    bind("InvalidateFramebuffer", "InvalidateFramebuffer", PLAIN),
    bind(
        "InvalidateSubFramebuffer",
        "InvalidateSubFramebuffer",
        PLAIN,
    ),
    bind("WindowRectangles", "WindowRectanglesEXT", PLAIN),
    bind("StartTiling", "StartTilingQCOM", PLAIN),
    bind("EndTiling", "EndTilingQCOM", PLAIN),
    bind("FenceSync", "FenceSync", PLAIN),
    bind("IsSync", "IsSync", PLAIN),
    bind("ClientWaitSync", "ClientWaitSync", PLAIN),
    bind("WaitSync", "WaitSync", PLAIN),
    bind("DeleteSync", "DeleteSync", PLAIN),
    bind("DeleteFences", "DeleteFencesNV", PLAIN),
    bind("FinishFence", "FinishFenceNV", PLAIN),
    bind("GenFences", "GenFencesNV", PLAIN),
    bind("SetFence", "SetFenceNV", PLAIN),
    bind("TestFence", "TestFenceNV", PLAIN),
    bind("GetInternalformativ", "GetInternalformativ", PLAIN),
];

/// The extensions that Skia reports but the bindings do not provide.
/// `kBlocklistExtensions`.
const BLOCKLIST_EXTENSIONS: &[&str] = &[
    "GL_APPLE_framebuffer_multisample",
    "GL_ARB_ES3_1_compatibility",
    "GL_ARB_draw_indirect",
    "GL_ARB_invalidate_subdata",
    "GL_ARB_multi_draw_indirect",
    "GL_ARB_sample_shading",
    "GL_ARB_texture_barrier",
    "GL_CHROMIUM_framebuffer_mixed_samples",
    "GL_EXT_direct_state_access",
    "GL_EXT_multi_draw_indirect",
    "GL_EXT_raster_multisample",
    "GL_NV_bindless_texture",
    "GL_NV_framebuffer_mixed_samples",
    "GL_NV_texture_barrier",
    "GL_OES_sample_shading",
    "GL_EXT_draw_instanced",
];

/// The driver functions that the GL_KHR_debug functions need, which are
/// checked together.
const KHR_DEBUG_FUNCTIONS: &[&str] = &[
    "DebugMessageControlKHR",
    "DebugMessageInsertKHR",
    "DebugMessageCallbackKHR",
    "GetDebugMessageLogKHR",
    "PushDebugGroupKHR",
    "PopDebugGroupKHR",
    "ObjectLabelKHR",
];

/// The `BIND_EXTENSION` lines of the KHR_debug group, which are bound only when
/// every one of [`KHR_DEBUG_FUNCTIONS`] is loaded.
const KHR_DEBUG_BINDINGS: &[Binding] = &[
    bind("DebugMessageControl", "DebugMessageControlKHR", PLAIN),
    bind("DebugMessageInsert", "DebugMessageInsertKHR", PLAIN),
    bind("DebugMessageCallback", "DebugMessageCallbackKHR", PLAIN),
    bind("GetDebugMessageLog", "GetDebugMessageLogKHR", PLAIN),
    bind("PushDebugGroup", "PushDebugGroupKHR", PLAIN),
    bind("PopDebugGroup", "PopDebugGroupKHR", PLAIN),
    bind("ObjectLabel", "ObjectLabelKHR", PLAIN),
];

/// The string queries of the bindings that the GetString hook uses. The
/// `GL_VERSION` and `GL_SHADING_LANGUAGE_VERSION` answers are the fake strings
/// of the version override. Other names are answered by the driver.
pub fn get_string_hook(
    gl_version_string: &str,
    glsl_version_string: &str,
    name: u32,
    driver: impl FnOnce(u32) -> Option<String>,
) -> Option<String> {
    match name {
        GL_VERSION => Some(gl_version_string.to_string()),
        GL_SHADING_LANGUAGE_VERSION => Some(glsl_version_string.to_string()),
        _ => driver(name),
    }
}

/// `kGLES`, the trait of the emulated GL sync object.
///
/// The GLsync handle of the C++ is a pointer to `EGLFenceData`. Here it is the
/// position of the data in a list, plus one, so that 0 is the null sync.
pub type GlSync = usize;

/// `EGLFenceData`: the EGL sync and the display that it was created on.
struct EglFenceData {
    sync: EglSync,
    display: Rc<dyn EglDisplayApi>,
}

/// The GL sync functions that are emulated with `EGL_KHR_fence_sync`:
/// `glFenceSyncEmulateEGL`, `glDeleteSyncEmulateEGL`,
/// `glClientWaitSyncEmulateEGL`, `glWaitSyncEmulateEGL` and
/// `glIsSyncEmulateEGL`.
pub struct EglFenceEmulation {
    /// `eglGetCurrentDisplay()`: the display that new syncs are made on.
    current_display: Rc<dyn EglDisplayApi>,
    /// `GetDefaultDisplayEGL()`: the display whose extensions the waits check.
    default_display: Rc<dyn EglDisplayApi>,
    fences: RefCell<FenceTable>,
}

/// The live syncs. A deleted sync frees its position, which the next new sync
/// reuses, so the table does not grow with the number of syncs ever made.
#[derive(Default)]
struct FenceTable {
    slots: Vec<Option<EglFenceData>>,
    free: Vec<usize>,
}

impl EglFenceEmulation {
    /// Makes the emulation for the given displays.
    pub fn new(
        current_display: Rc<dyn EglDisplayApi>,
        default_display: Rc<dyn EglDisplayApi>,
    ) -> Self {
        Self {
            current_display,
            default_display,
            fences: RefCell::new(FenceTable::default()),
        }
    }

    /// `glFenceSyncEmulateEGL`. `global_fence_sync` is whether the context's
    /// display has `EGL_ANGLE_global_fence_sync`, which the caller reads from the
    /// context. Returns the new sync, or 0 when EGL cannot make it.
    ///
    /// The `DCHECK`s on `condition` and `flags` are debug assertions.
    pub fn fence_sync(&self, condition: u32, flags: u32, global_fence_sync: bool) -> GlSync {
        debug_assert!(condition == GL_SYNC_GPU_COMMANDS_COMPLETE);
        debug_assert!(flags == 0);

        // Prefer EGL_ANGLE_global_fence_sync as it guarantees synchronization
        // with past submissions from all contexts, rather than the current
        // context.
        let sync_type = if global_fence_sync {
            EGL_SYNC_GLOBAL_FENCE_ANGLE
        } else {
            crate::gl_display_egl_api::EGL_SYNC_FENCE_KHR
        };

        let display = self.current_display.clone();
        let sync = display.create_sync(sync_type, &[]);
        let mut table = self.fences.borrow_mut();
        let data = Some(EglFenceData { sync, display });
        let index = match table.free.pop() {
            Some(index) => {
                table.slots[index] = data;
                index
            }
            None => {
                table.slots.push(data);
                table.slots.len() - 1
            }
        };
        index + 1
    }

    /// `glDeleteSyncEmulateEGL`. A handle that is not known is ignored, where
    /// C++ would read freed memory.
    pub fn delete_sync(&self, sync: GlSync) {
        let Some(index) = sync.checked_sub(1) else {
            return;
        };
        // The borrow ends before the EGL call, which may run other code.
        let slot = {
            let mut table = self.fences.borrow_mut();
            let Some(slot) = table.slots.get_mut(index).and_then(Option::take) else {
                return;
            };
            table.free.push(index);
            slot
        };
        let _ = slot.display.destroy_sync(slot.sync);
    }

    /// `glClientWaitSyncEmulateEGL`. Returns `GL_CONDITION_SATISFIED`,
    /// `GL_TIMEOUT_EXPIRED`, or `GL_WAIT_FAILED`. The C++ `NOTREACHED` for any
    /// other EGL result maps to `GL_WAIT_FAILED`. An unknown handle also gives
    /// `GL_WAIT_FAILED`.
    pub fn client_wait_sync(&self, sync: GlSync, flags: u32, timeout: u64) -> u32 {
        let Some((egl_sync, display)) = self.lookup(sync) else {
            return GL_WAIT_FAILED;
        };
        let egl_flags = if flags & GL_SYNC_FLUSH_COMMANDS_BIT != 0 {
            EGL_SYNC_FLUSH_COMMANDS_BIT
        } else {
            0
        };
        match display.client_wait_sync(egl_sync, egl_flags, timeout) {
            EGL_CONDITION_SATISFIED => GL_CONDITION_SATISFIED,
            EGL_TIMEOUT_EXPIRED => GL_TIMEOUT_EXPIRED,
            _ => GL_WAIT_FAILED,
        }
    }

    /// `glWaitSyncEmulateEGL`. `timeout` must be `GL_TIMEOUT_IGNORED`, as a
    /// `DCHECK` says.
    pub fn wait_sync(&self, sync: GlSync, flags: u32, timeout: u64) {
        debug_assert!(timeout == GL_TIMEOUT_IGNORED);
        debug_assert!(flags == 0);

        let Some((egl_sync, display)) = self.lookup(sync) else {
            return;
        };
        if !self.default_display.supports(EglExtension::KhrWaitSync) {
            // The wait is done as a client wait, which waits forever.
            let _ = display.client_wait_sync(egl_sync, 0, EGL_FOREVER_KHR);
            return;
        }

        let result = display.wait_sync(egl_sync, 0);
        debug_assert!(result == EGL_TRUE);
    }

    /// `glIsSyncEmulateEGL`. The C++ is `NOTREACHED`, so the answer is always
    /// `GL_FALSE` here.
    pub fn is_sync(&self, sync: GlSync) -> u32 {
        let _ = sync;
        GL_FALSE
    }

    fn lookup(&self, sync: GlSync) -> Option<(EglSync, Rc<dyn EglDisplayApi>)> {
        let table = self.fences.borrow();
        let data = table.slots.get(sync.checked_sub(1)?)?.as_ref()?;
        Some((data.sync, data.display.clone()))
    }
}

/// What a bound entry of the interface does around the driver call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wrapper {
    /// The driver function itself.
    None,
    /// `timed_compile_shader`: the compile status is read after the call.
    TimedCompileShader,
    /// `timed_link_function`: the link status is read after the call.
    TimedLinkProgram,
    /// The GL sync is emulated with EGL.
    EglFenceEmulation,
    /// `GetStringHook`: the version strings are answered from the override,
    /// and the other names by the driver. Used only with the override.
    GetStringHook,
}

/// One entry of the interface: the GL function it calls and the wrappers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundFunction {
    /// The name of the driver function that is called, without the `gl` prefix,
    /// such as `Clear`.
    pub chrome_name: &'static str,
    /// The wrappers, from `BindWithTraits`.
    pub traits: BindTraits,
    /// The wrapper of the entry that is not a plain `BIND`.
    pub wrapper: Wrapper,
}

/// The `GrGLInterface` of the C++, as the decisions that built it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrGlInterface {
    /// `fStandard`.
    pub standard: GrGlStandard,
    /// `fExtensions`, after the blocklist and the additions.
    pub extensions: BTreeSet<String>,
    /// The entries that are bound, by their Skia name. An entry is missing
    /// when the driver does not have its function. The fence entries are
    /// emulated when the driver has no fence sync.
    pub functions: std::collections::BTreeMap<&'static str, BoundFunction>,
    /// The version strings of the `GetString` override, when it is used.
    pub get_string_override: Option<(&'static str, &'static str)>,
}

/// `CreateGrGLInterface`.
///
/// `extensions` are the extension names that Skia reads from the context, or
/// `None` when that fails. `emulation_displays` is the pair of
/// `eglGetCurrentDisplay()` and `GetDefaultDisplayEGL()`, or `None` when there
/// is no default display. The fence emulation is then not used.
///
/// The `LOG(ERROR)` of a failed extension query is not written. The C++
/// `NOTIMPLEMENTED` and the progress reporter are not here.
pub fn create_gr_gl_interface(
    version_info: &GlVersionInfo,
    driver: &dyn GlDriverProcs,
    extensions: Option<BTreeSet<String>>,
    emulation_displays: Option<(Rc<dyn EglDisplayApi>, Rc<dyn EglDisplayApi>)>,
) -> Option<GrGlInterface> {
    let standard = GrGlStandard::Gles;

    // Depending on the advertised version and extensions, skia checks for
    // existence of entrypoints. However some of those we don't yet handle in
    // gl_bindings, so we need to fake the version to the maximum fully
    // supported by the bindings (ES 3.0), and blocklist extensions that skia
    // handles but bindings don't.
    let get_string_override = if version_info.is_at_least_gles(3, 1) {
        let version = version_info.get_fake_version_strings(3, 0);
        Some((version.gl_version, version.glsl_version))
    } else {
        None
    };

    let mut extensions = extensions?;
    for extension in BLOCKLIST_EXTENSIONS {
        extensions.remove(*extension);
    }

    let mut functions = std::collections::BTreeMap::new();
    for binding in BINDINGS {
        if driver.is_loaded(binding.chrome) {
            functions.insert(
                binding.skia,
                BoundFunction {
                    chrome_name: binding.chrome,
                    traits: binding.traits,
                    wrapper: Wrapper::None,
                },
            );
        }
    }

    // `functions->fGetString = get_string`: always set. It is the hook with the
    // version override, and the driver's `glGetString` otherwise. It is not
    // checked against the driver, as in C++.
    functions.insert(
        "GetString",
        BoundFunction {
            chrome_name: "GetString",
            traits: PLAIN,
            wrapper: if get_string_override.is_some() {
                Wrapper::GetStringHook
            } else {
                Wrapper::None
            },
        },
    );

    // `functions->fProgramBinary = gl->glProgramBinaryFn`: assigned directly,
    // without a wrapper. It is bound only when the driver has it.
    if driver.is_loaded("ProgramBinary") {
        functions.insert(
            "ProgramBinary",
            BoundFunction {
                chrome_name: "ProgramBinary",
                traits: PLAIN,
                wrapper: Wrapper::None,
            },
        );
    }

    // The timed compile and link go in place of the plain BIND entries.
    if driver.is_loaded("CompileShader") {
        functions.insert(
            "CompileShader",
            BoundFunction {
                chrome_name: "CompileShader",
                traits: PLAIN,
                wrapper: Wrapper::TimedCompileShader,
            },
        );
    }
    if driver.is_loaded("LinkProgram") {
        functions.insert(
            "LinkProgram",
            BoundFunction {
                chrome_name: "LinkProgram",
                traits: PLAIN,
                wrapper: Wrapper::TimedLinkProgram,
            },
        );
    }

    // Some drivers report GL_KHR_debug but do not provide functions. Validate
    // and remove reported extension from the list if necessary. See
    // https://crbug.com/1008125
    if KHR_DEBUG_FUNCTIONS
        .iter()
        .all(|name| driver.is_loaded(name))
    {
        for binding in KHR_DEBUG_BINDINGS {
            functions.insert(
                binding.skia,
                BoundFunction {
                    chrome_name: binding.chrome,
                    traits: binding.traits,
                    wrapper: Wrapper::None,
                },
            );
        }
    } else {
        extensions.remove("GL_KHR_debug");
    }

    // Emulate APPLE_sync via egl, when GL has no fence sync and the default
    // display has the EGL fence.
    if !driver.is_loaded("FenceSync") {
        if let Some((_, default_display)) = emulation_displays
            .as_ref()
            .filter(|(_, default)| default.supports(EglExtension::KhrFenceSync))
        {
            extensions.insert("GL_APPLE_sync".to_string());
            let _ = default_display;
            for name in [
                "FenceSync",
                "IsSync",
                "ClientWaitSync",
                "WaitSync",
                "DeleteSync",
            ] {
                functions.insert(
                    name,
                    BoundFunction {
                        chrome_name: name,
                        traits: PLAIN,
                        wrapper: Wrapper::EglFenceEmulation,
                    },
                );
            }
        }
    }

    Some(GrGlInterface {
        standard,
        extensions,
        functions,
        get_string_override,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use ui_gfx_s1::extension_set::ExtensionSet;

    use super::*;

    /// A driver that has the functions named in `loaded`, and every other one
    /// when `all` is set.
    struct FakeDriver {
        all: bool,
        loaded: Vec<&'static str>,
    }

    impl GlDriverProcs for FakeDriver {
        fn is_loaded(&self, chrome_name: &str) -> bool {
            self.all || self.loaded.contains(&chrome_name)
        }
    }

    /// The version info of an OpenGL ES string, with no extensions.
    fn version_info(version: &str) -> GlVersionInfo {
        GlVersionInfo::new(
            Some(version),
            Some("fake renderer"),
            &ExtensionSet::default(),
        )
        .expect("a valid OpenGL ES version string")
    }

    fn extensions(names: &[&str]) -> Option<BTreeSet<String>> {
        Some(names.iter().map(|name| name.to_string()).collect())
    }

    #[test]
    fn get_string_hook_answers_the_version_strings() {
        let driver = |name| Some(format!("driver {name}"));
        assert_eq!(
            get_string_hook("3.0 fake", "300 fake", GL_VERSION, driver),
            Some("3.0 fake".to_string())
        );
        assert_eq!(
            get_string_hook("3.0 fake", "300 fake", GL_SHADING_LANGUAGE_VERSION, driver),
            Some("300 fake".to_string())
        );
        assert_eq!(
            get_string_hook("3.0 fake", "300 fake", 0x1F00, driver),
            Some("driver 7936".to_string())
        );
    }

    #[test]
    fn blocklisted_extensions_are_removed() {
        let driver = FakeDriver {
            all: true,
            loaded: vec![],
        };
        let version = version_info("OpenGL ES 2.0");
        let built = create_gr_gl_interface(
            &version,
            &driver,
            extensions(&["GL_EXT_draw_instanced", "GL_KHR_texture_compression"]),
            None,
        )
        .expect("the extensions were read");
        assert!(!built.extensions.contains("GL_EXT_draw_instanced"));
        assert!(built.extensions.contains("GL_KHR_texture_compression"));
    }

    #[test]
    fn a_failed_extension_query_gives_no_interface() {
        let driver = FakeDriver {
            all: true,
            loaded: vec![],
        };
        let version = version_info("OpenGL ES 2.0");
        assert!(create_gr_gl_interface(&version, &driver, None, None).is_none());
    }

    #[test]
    fn clear_is_droppable_and_finish_is_slow() {
        let driver = FakeDriver {
            all: true,
            loaded: vec![],
        };
        let version = version_info("OpenGL ES 2.0");
        let built =
            create_gr_gl_interface(&version, &driver, extensions(&[]), None).expect("extensions");
        assert_eq!(
            built.functions["Clear"].traits,
            BindTraits {
                droppable: true,
                slow: false
            }
        );
        assert_eq!(
            built.functions["Finish"].traits,
            BindTraits {
                droppable: false,
                slow: true
            }
        );
        // BindTexture has no wrapper on Linux, since its flush is macOS only.
        assert_eq!(built.functions["BindTexture"].traits, PLAIN);
    }

    #[test]
    fn missing_driver_functions_are_not_bound() {
        let driver = FakeDriver {
            all: false,
            loaded: vec!["Clear"],
        };
        let version = version_info("OpenGL ES 2.0");
        let built =
            create_gr_gl_interface(&version, &driver, extensions(&[]), None).expect("extensions");
        assert!(built.functions.contains_key("Clear"));
        assert!(!built.functions.contains_key("Finish"));
        assert!(!built.functions.contains_key("CompileShader"));
    }

    #[test]
    fn khr_debug_is_removed_when_its_functions_are_missing() {
        let driver = FakeDriver {
            all: false,
            loaded: vec!["DebugMessageControlKHR"],
        };
        let version = version_info("OpenGL ES 2.0");
        let built = create_gr_gl_interface(&version, &driver, extensions(&["GL_KHR_debug"]), None)
            .expect("extensions");
        assert!(!built.extensions.contains("GL_KHR_debug"));
        assert!(!built.functions.contains_key("DebugMessageControl"));
    }

    #[test]
    fn version_override_applies_from_es_3_1() {
        let driver = FakeDriver {
            all: true,
            loaded: vec![],
        };
        let version = version_info("OpenGL ES 3.1");
        let built =
            create_gr_gl_interface(&version, &driver, extensions(&[]), None).expect("extensions");
        assert!(built.get_string_override.is_some());
    }

    /// An EGL display that records the sync calls, for the emulation tests.
    struct SyncDisplay {
        calls: RefCell<Vec<String>>,
        wait_sync_supported: bool,
        base: ui_gl_s1::gl_display::GlDisplayBase,
    }

    impl ui_gl_s1::gl_display::GlDisplay for SyncDisplay {
        fn base(&self) -> &ui_gl_s1::gl_display::GlDisplayBase {
            &self.base
        }
        fn get_display(&self) -> Option<usize> {
            None
        }
        fn shutdown(&mut self) {}
        fn is_initialized(&self) -> bool {
            true
        }
        fn initialize(&mut self, _other: &dyn ui_gl_s1::gl_display::GlDisplay) -> bool {
            true
        }
    }

    impl ui_gl_s1::gl_display::GlDisplayEgl for SyncDisplay {
        fn get_display_for_current_context() -> Option<Box<dyn ui_gl_s1::gl_display::GlDisplayEgl>>
        where
            Self: Sized,
        {
            None
        }
        fn set_display(&mut self, _display: usize) {}
        fn get_native_display(&self) -> ui_gl_s1::gl_display::EglDisplayPlatform {
            ui_gl_s1::gl_display::EglDisplayPlatform::default()
        }
        fn enable_angle_debug_layer() {}
        fn get_display_type(&self) -> ui_gl_s1::gl_display::DisplayType {
            ui_gl_s1::gl_display::DisplayType::default()
        }
        fn is_egl_surfaceless_context_supported(&mut self) -> bool {
            false
        }
        fn is_egl_context_priority_supported(&mut self) -> bool {
            false
        }
        fn is_android_native_fence_sync_supported(&mut self) -> bool {
            false
        }
        fn is_angle_external_context_and_surface_supported(&mut self) -> bool {
            false
        }
        fn initialize_with_displays(
            &mut self,
            _supports_angle: bool,
            _init_displays: &[ui_gl_s1::gl_display::DisplayType],
            _native_display: ui_gl_s1::gl_display::EglDisplayPlatform,
        ) -> bool {
            true
        }
        fn initialize_for_testing(&mut self) {}
        fn initialize_extension_settings(&mut self) -> bool {
            true
        }
    }

    impl EglDisplayApi for SyncDisplay {
        fn egl_display(&self) -> usize {
            1
        }
        fn supports(&self, extension: EglExtension) -> bool {
            extension == EglExtension::KhrWaitSync && self.wait_sync_supported
        }
        fn native_fence_sync_supported(&self) -> bool {
            false
        }
        fn current_display(&self) -> usize {
            1
        }
        fn choose_config_count(&self, _attribs: &[EglInt]) -> Option<usize> {
            None
        }
        fn choose_configs(&self, _attribs: &[EglInt], _max: usize) -> Option<Vec<usize>> {
            None
        }
        fn get_config_attrib(&self, _config: usize, _attribute: EglInt) -> Option<EglInt> {
            None
        }
        fn create_window_surface(&self, _c: usize, _w: usize, _a: &[EglInt]) -> usize {
            0
        }
        fn create_pbuffer_surface(&self, _c: usize, _a: &[EglInt]) -> usize {
            0
        }
        fn destroy_surface(&self, _s: usize) -> bool {
            false
        }
        fn swap_buffers(&self, _s: usize) -> bool {
            false
        }
        fn swap_buffers_with_damage(&self, _s: usize, _r: &[EglInt], _n: EglInt) -> bool {
            false
        }
        fn swap_interval(&self, _i: EglInt) -> bool {
            false
        }
        fn query_surface(&self, _s: usize, _a: EglInt) -> Option<EglInt> {
            None
        }
        fn surface_attrib(&self, _s: usize, _a: EglInt, _v: EglInt) -> bool {
            false
        }
        fn query_surface_pointer(&self, _s: usize, _a: EglInt) -> Option<usize> {
            None
        }
        fn get_sync_values(&self, _s: usize) -> Option<(u64, u64, u64)> {
            None
        }
        fn get_msc_rate(&self, _s: usize) -> Option<(i32, i32)> {
            None
        }
        fn get_next_frame_id(&self, _s: usize) -> Option<u64> {
            None
        }
        fn get_compositor_timing_supported(&self, _s: usize, _n: EglInt) -> bool {
            false
        }
        fn get_frame_timestamp_supported(&self, _s: usize, _n: EglInt) -> bool {
            false
        }
        fn get_compositor_timing(&self, _s: usize, _n: EglInt) -> Option<i64> {
            None
        }
        fn get_frame_timestamps(&self, _s: usize, _f: u64, _n: &[EglInt]) -> Option<Vec<i64>> {
            None
        }
        fn create_sync(&self, sync_type: EglInt, _attribs: &[EglInt]) -> EglSync {
            self.calls
                .borrow_mut()
                .push(format!("create {sync_type:#x}"));
            7
        }
        fn destroy_sync(&self, sync: EglSync) -> bool {
            self.calls.borrow_mut().push(format!("destroy {sync}"));
            true
        }
        fn client_wait_sync(&self, sync: EglSync, flags: EglInt, timeout: u64) -> EglInt {
            self.calls
                .borrow_mut()
                .push(format!("client_wait {sync} {flags} {timeout}"));
            EGL_CONDITION_SATISFIED
        }
        fn wait_sync(&self, sync: EglSync, flags: EglInt) -> EglInt {
            self.calls.borrow_mut().push(format!("wait {sync} {flags}"));
            EGL_TRUE
        }
    }

    fn sync_display(wait_sync_supported: bool) -> Rc<SyncDisplay> {
        Rc::new(SyncDisplay {
            calls: RefCell::new(Vec::new()),
            wait_sync_supported,
            base: ui_gl_s1::gl_display::GlDisplayBase::new(
                0,
                ui_gl_s1::gpu_preference::DisplayKey::Default,
                ui_gl_s1::gl_display::DisplayPlatform::Egl,
            ),
        })
    }

    #[test]
    fn emulated_sync_is_created_waited_and_deleted_on_its_display() {
        let display = sync_display(true);
        let emulation = EglFenceEmulation::new(display.clone(), display.clone());
        let sync = emulation.fence_sync(GL_SYNC_GPU_COMMANDS_COMPLETE, 0, false);
        assert_ne!(sync, 0);
        emulation.wait_sync(sync, 0, GL_TIMEOUT_IGNORED);
        assert_eq!(
            emulation.client_wait_sync(sync, GL_SYNC_FLUSH_COMMANDS_BIT, 5),
            GL_CONDITION_SATISFIED
        );
        emulation.delete_sync(sync);
        assert_eq!(
            display.calls.borrow().as_slice(),
            [
                "create 0x30f9",
                "wait 7 0",
                "client_wait 7 1 5",
                "destroy 7",
            ]
        );
    }

    #[test]
    fn global_fence_sync_uses_the_angle_sync_type() {
        let display = sync_display(true);
        let emulation = EglFenceEmulation::new(display.clone(), display.clone());
        let _ = emulation.fence_sync(GL_SYNC_GPU_COMMANDS_COMPLETE, 0, true);
        assert_eq!(display.calls.borrow().as_slice(), ["create 0x33af"]);
    }

    #[test]
    fn wait_without_wait_sync_is_a_forever_client_wait() {
        let display = sync_display(false);
        let emulation = EglFenceEmulation::new(display.clone(), display.clone());
        let sync = emulation.fence_sync(GL_SYNC_GPU_COMMANDS_COMPLETE, 0, false);
        emulation.wait_sync(sync, 0, GL_TIMEOUT_IGNORED);
        assert_eq!(
            display.calls.borrow().last().map(String::as_str),
            Some("client_wait 7 0 18446744073709551615")
        );
    }

    #[test]
    fn unknown_sync_handle_is_a_failed_wait() {
        let display = sync_display(true);
        let emulation = EglFenceEmulation::new(display.clone(), display);
        assert_eq!(emulation.client_wait_sync(42, 0, 0), GL_WAIT_FAILED);
        assert_eq!(emulation.is_sync(42), GL_FALSE);
        emulation.delete_sync(42);
    }

    #[test]
    fn deleted_sync_positions_are_reused() {
        let display = sync_display(true);
        let emulation = EglFenceEmulation::new(display.clone(), display.clone());
        let first = emulation.fence_sync(GL_SYNC_GPU_COMMANDS_COMPLETE, 0, false);
        emulation.delete_sync(first);
        let second = emulation.fence_sync(GL_SYNC_GPU_COMMANDS_COMPLETE, 0, false);
        // The table does not grow: the freed position is the one used again.
        assert_eq!(first, second);
        assert_eq!(
            emulation.client_wait_sync(second, 0, 1),
            GL_CONDITION_SATISFIED
        );
    }

    #[test]
    fn get_string_is_always_bound_and_program_binary_only_when_loaded() {
        let driver = FakeDriver {
            all: false,
            loaded: Vec::new(),
        };
        let plain = create_gr_gl_interface(
            &version_info("OpenGL ES 2.0"),
            &driver,
            extensions(&[]),
            None,
        )
        .expect("extensions");
        assert_eq!(plain.functions["GetString"].wrapper, Wrapper::None);
        assert!(plain.get_string_override.is_none());
        assert!(!plain.functions.contains_key("ProgramBinary"));

        let overridden = create_gr_gl_interface(
            &version_info("OpenGL ES 3.1"),
            &driver,
            extensions(&[]),
            None,
        )
        .expect("extensions");
        assert_eq!(
            overridden.functions["GetString"].wrapper,
            Wrapper::GetStringHook
        );
        assert!(overridden.get_string_override.is_some());

        let with_binary = FakeDriver {
            all: false,
            loaded: vec!["ProgramBinary"],
        };
        let built = create_gr_gl_interface(
            &version_info("OpenGL ES 2.0"),
            &with_binary,
            extensions(&[]),
            None,
        )
        .expect("extensions");
        assert_eq!(
            built.functions["ProgramBinary"].chrome_name,
            "ProgramBinary"
        );
    }
}
