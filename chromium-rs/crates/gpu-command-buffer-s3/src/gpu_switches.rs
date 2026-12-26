// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/gpu_switches.h` and `.cc`, in `switches`.
//!
//! The command-line switches used by the command buffer service. Each is the
//! name of a switch, as in C++.

/// Always return success when compiling a shader. Linking will still fail.
pub const COMPILE_SHADER_ALWAYS_SUCCEEDS: &str = "compile-shader-always-succeeds";
/// Disable the GL error log limit.
pub const DISABLE_GL_ERROR_LIMIT: &str = "disable-gl-error-limit";
/// Disable the GLSL translator.
pub const DISABLE_GLSL_TRANSLATOR: &str = "disable-glsl-translator";
/// Turn off user-defined name hashing in shaders.
pub const DISABLE_SHADER_NAME_HASHING: &str = "disable-shader-name-hashing";
/// Turn on logging GPU commands.
pub const ENABLE_GPU_COMMAND_LOGGING: &str = "enable-gpu-command-logging";
/// Turn on calling GL Error after every command.
pub const ENABLE_GPU_DEBUGGING: &str = "enable-gpu-debugging";
/// Enable GPU service logging. This is the same switch as the one in
/// gl_switches.cc, defined here again to avoid dependencies between DLLs.
pub const ENABLE_GPU_SERVICE_LOGGING_GPU: &str = "enable-gpu-service-logging";
/// Enable logging of GPU driver debug messages.
pub const ENABLE_GPU_DRIVER_DEBUG_LOGGING: &str = "enable-gpu-driver-debug-logging";
/// Enforce GL minimums.
pub const ENFORCE_GL_MINIMUMS: &str = "enforce-gl-minimums";
/// Sets the maximum GPU memory to use for discardable caches.
pub const FORCE_GPU_MEM_DISCARDABLE_LIMIT_MB: &str = "force-gpu-mem-discardable-limit-mb";
/// Sets the maximum texture size in pixels.
pub const FORCE_MAX_TEXTURE_SIZE: &str = "force-max-texture-size";
/// Sets the maximum size of the in-memory GPU program cache, in kb.
pub const GPU_PROGRAM_CACHE_SIZE_KB: &str = "gpu-program-cache-size-kb";
/// Simulates shared textures when share groups are not available. Not available
/// everywhere.
pub const ENABLE_THREADED_TEXTURE_MAILBOXES: &str = "enable-threaded-texture-mailboxes";
/// Include ANGLE's intermediate representation (AST) output in shader
/// compilation info logs.
pub const GL_SHADER_INTERM_OUTPUT: &str = "gl-shader-interm-output";
/// Enable Vulkan support and select the Vulkan implementation. The flag
/// `--enable-features=Vulkan` must also be used to select Vulkan for
/// compositing and rasterization.
pub const USE_VULKAN: &str = "use-vulkan";
/// The value of `USE_VULKAN` for the native implementation.
pub const VULKAN_IMPLEMENTATION_NAME_NATIVE: &str = "native";
/// The value of `USE_VULKAN` for the SwiftShader implementation.
pub const VULKAN_IMPLEMENTATION_NAME_SWIFTSHADER: &str = "swiftshader";
/// Disables VK_KHR_surface. Instead of a swapchain, bitblt is used to present
/// the render result on screen.
pub const DISABLE_VULKAN_SURFACE: &str = "disable-vulkan-surface";
/// Disable DumpWithoutCrashing on ANGLE portability messages. GPU integration
/// tests use this to avoid failures on bots.
pub const DISABLE_DUMP_WITHOUT_CRASHING_ON_ANGLE_PORTABILITY_MESSAGES: &str =
    "disable-dump-without-crashing-on-angle-portability-messages";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names_match_cpp() {
        assert_eq!(USE_VULKAN, "use-vulkan");
        assert_eq!(GPU_PROGRAM_CACHE_SIZE_KB, "gpu-program-cache-size-kb");
        assert_eq!(VULKAN_IMPLEMENTATION_NAME_SWIFTSHADER, "swiftshader");
    }
}
