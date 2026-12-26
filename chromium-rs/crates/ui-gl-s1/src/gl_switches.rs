// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_switches.h`: the command-line switches, the GL implementation
//! names and the features used by `ui/gl`.
//!
//! The header declares the values in `gl_switches.cc`, which is not in this
//! slice. The values are copied here so that the names are the same on the
//! command line. The feature defaults are the Linux defaults.

use chromium_base::feature::Feature;

// The GL implementation names that can be passed to --use-gl.
pub const GL_IMPLEMENTATION_EGL_NAME: &str = "egl";
pub const GL_IMPLEMENTATION_ANGLE_NAME: &str = "angle";
pub const GL_IMPLEMENTATION_MOCK_NAME: &str = "mock";
pub const GL_IMPLEMENTATION_STUB_NAME: &str = "stub";
pub const GL_IMPLEMENTATION_DISABLED_NAME: &str = "disabled";

pub const ANGLE_IMPLEMENTATION_DEFAULT_NAME: &str = "default";
pub const ANGLE_IMPLEMENTATION_D3D11_NAME: &str = "d3d11";
pub const ANGLE_IMPLEMENTATION_D3D11ON12_NAME: &str = "d3d11on12";
pub const ANGLE_IMPLEMENTATION_D3D11_WARP_NAME: &str = "d3d11-warp";
pub const ANGLE_IMPLEMENTATION_D3D11_WARP_FOR_WEBGL_NAME: &str = "d3d11-warp-webgl";
pub const ANGLE_IMPLEMENTATION_OPENGL_NAME: &str = "gl";
pub const ANGLE_IMPLEMENTATION_OPENGL_EGL_NAME: &str = "gl-egl";
pub const ANGLE_IMPLEMENTATION_OPENGLES_NAME: &str = "gles";
pub const ANGLE_IMPLEMENTATION_OPENGLES_EGL_NAME: &str = "gles-egl";
pub const ANGLE_IMPLEMENTATION_NULL_NAME: &str = "null";
pub const ANGLE_IMPLEMENTATION_VULKAN_NAME: &str = "vulkan";
pub const ANGLE_IMPLEMENTATION_SWIFT_SHADER_NAME: &str = "swiftshader";
pub const ANGLE_IMPLEMENTATION_SWIFT_SHADER_FOR_WEBGL_NAME: &str = "swiftshader-webgl";
pub const ANGLE_IMPLEMENTATION_METAL_NAME: &str = "metal";
pub const ANGLE_IMPLEMENTATION_NONE_NAME: &str = "";
pub const ANGLE_IMPLEMENTATION_D3D11_NULL_NAME: &str = "d3d11-null";
pub const ANGLE_IMPLEMENTATION_OPENGL_NULL_NAME: &str = "gl-null";
pub const ANGLE_IMPLEMENTATION_OPENGLES_NULL_NAME: &str = "gles-null";
pub const ANGLE_IMPLEMENTATION_VULKAN_NULL_NAME: &str = "vulkan-null";
pub const ANGLE_IMPLEMENTATION_METAL_NULL_NAME: &str = "metal-null";

pub const CMD_DECODER_VALIDATING_NAME: &str = "validating";
pub const CMD_DECODER_PASSTHROUGH_NAME: &str = "passthrough";

pub const SWAP_CHAIN_FORMAT_NV12: &str = "nv12";
pub const SWAP_CHAIN_FORMAT_YUY2: &str = "yuy2";
pub const SWAP_CHAIN_FORMAT_BGRA: &str = "bgra";
pub const SWAP_CHAIN_FORMAT_P010: &str = "p010";

// The switches, `switches::` in C++.

/// Disable workarounds for various GPU driver bugs.
pub const DISABLE_GPU_DRIVER_BUG_WORKAROUNDS: &str = "disable-gpu-driver-bug-workarounds";
/// Stop the GPU from synchronizing presentation with vblank.
pub const DISABLE_GPU_VSYNC: &str = "disable-gpu-vsync";
/// Turns on GPU logging (debug build only).
pub const ENABLE_GPU_SERVICE_LOGGING: &str = "enable-gpu-service-logging";
/// Turns on GPU tracing.
pub const ENABLE_GPU_SERVICE_TRACING: &str = "enable-gpu-service-tracing";
pub const USE_ANGLE: &str = "use-angle";
pub const USE_CMD_DECODER: &str = "use-cmd-decoder";
pub const ENABLE_ANGLE_FEATURES: &str = "enable-angle-features";
pub const DISABLE_ANGLE_FEATURES: &str = "disable-angle-features";
pub const USE_GL: &str = "use-gl";
pub const GPU_NO_CONTEXT_LOST: &str = "gpu-no-context-lost";
pub const TEST_GL_LIB: &str = "test-gl-lib";
pub const USE_GPU_IN_TESTS: &str = "use-gpu-in-tests";
pub const ENABLE_SGI_VIDEO_SYNC: &str = "enable-sgi-video-sync";
pub const DISABLE_GL_EXTENSIONS: &str = "disable-gl-extensions";
pub const DISABLE_DIRECT_COMPOSITION: &str = "disable-direct-composition";
pub const ENABLE_DIRECT_COMPOSITION_VIDEO_OVERLAYS: &str =
    "enable-direct-composition-video-overlays";
pub const USE_ADAPTER_LUID: &str = "use-adapter-luid";
pub const ENABLE_UNSAFE_SWIFT_SHADER: &str = "enable-unsafe-swiftshader";
pub const DISABLE_D3D11_WARP: &str = "disable-d3d11-warp";
pub const DIRECT_COMPOSITION_VIDEO_SWAP_CHAIN_FORMAT: &str =
    "direct-composition-video-swap-chain-format";
pub const TINT_DC_LAYER: &str = "tint-dc-layer";
pub const WEBVIEW_DRAW_FUNCTOR_USES_VULKAN: &str = "webview-draw-functor-uses-vulkan";

// These flags are used by the test harness code, not passed in by users.
pub const DISABLE_GL_DRAWING_FOR_TESTS: &str = "disable-gl-drawing-for-tests";
pub const OVERRIDE_USE_SOFTWARE_GL_FOR_TESTS: &str = "override-use-software-gl-for-tests";

/// The switches that are copied from the browser's GPU process host to the GPU
/// process. `kUseDynamicAngle` is left out: it is only declared when
/// `USE_STATIC_ANGLE` is set, which this port does not handle. `kFakeVsyncRate`
/// is only declared on Windows.
pub const GL_SWITCHES_COPIED_FROM_GPU_PROCESS_HOST: &[&str] = &[
    DISABLE_GPU_DRIVER_BUG_WORKAROUNDS,
    DISABLE_GPU_VSYNC,
    ENABLE_GPU_SERVICE_LOGGING,
    ENABLE_GPU_SERVICE_TRACING,
    ENABLE_SGI_VIDEO_SYNC,
    GPU_NO_CONTEXT_LOST,
    DISABLE_GL_DRAWING_FOR_TESTS,
    OVERRIDE_USE_SOFTWARE_GL_FOR_TESTS,
    USE_ANGLE,
    DISABLE_DIRECT_COMPOSITION,
    ENABLE_DIRECT_COMPOSITION_VIDEO_OVERLAYS,
    DIRECT_COMPOSITION_VIDEO_SWAP_CHAIN_FORMAT,
    TINT_DC_LAYER,
    ENABLE_UNSAFE_SWIFT_SHADER,
    DISABLE_D3D11_WARP,
];

/// `mirrors a subset of VkPhysicalDeviceProperties`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VulkanPhysicalDeviceProperties {
    pub driver_version: u32,
    pub vendor_id: u32,
    pub device_id: u32,
    pub device_name: String,
}

// The features, `features::` in C++. The name of each feature is its C++
// identifier without the leading `k`, as `BASE_FEATURE` makes it.

pub const DCOMP_DEBUG_VISUALIZATION: Feature = Feature {
    name: "DCompDebugVisualization",
    enabled_by_default: false,
};
pub const DCOMP_TRIPLE_BUFFER_VIDEO_SWAP_CHAIN: Feature = Feature {
    name: "DCompTripleBufferVideoSwapChain",
    enabled_by_default: false,
};
pub const DIRECT_COMPOSITION_SOFTWARE_OVERLAYS: Feature = Feature {
    name: "DirectCompositionSoftwareOverlays",
    enabled_by_default: true,
};
pub const DIRECT_COMPOSITION_UNLIMITED_OVERLAYS: Feature = Feature {
    name: "DirectCompositionUnlimitedOverlays",
    enabled_by_default: false,
};
pub const DESKTOP_PLANE_REMOVAL_FOR_MF_FULL_SCREEN_LETTERBOX: Feature = Feature {
    name: "DesktopPlaneRemovalForMFFullScreenLetterbox",
    enabled_by_default: true,
};
pub const EGL_DUAL_GPU_RENDERING: Feature = Feature {
    name: "EGLDualGPURendering",
    // Enabled by default on macOS only.
    enabled_by_default: false,
};
pub const DEFAULT_ANGLE_VULKAN: Feature = Feature {
    name: "DefaultANGLEVulkan",
    enabled_by_default: false,
};
pub const VULKAN_FROM_ANGLE: Feature = Feature {
    name: "VulkanFromANGLE",
    enabled_by_default: false,
};
pub const DXGI_WAITABLE_SWAP_CHAIN: Feature = Feature {
    name: "DXGIWaitableSwapChain",
    enabled_by_default: false,
};
pub const DXGI_SWAP_CHAIN_PRESENT_INTERVAL0: Feature = Feature {
    name: "DXGISwapChainPresentInterval0",
    enabled_by_default: false,
};
pub const SKIP_VULKAN_BLOCKLIST: Feature = Feature {
    name: "SkipVulkanBlocklist",
    enabled_by_default: false,
};
/// Enabled by default on Android and Fuchsia only, so disabled here.
pub const VULKAN: Feature = Feature {
    name: "Vulkan",
    enabled_by_default: false,
};
