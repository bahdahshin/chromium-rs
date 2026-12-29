// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Command-line switch names from `gpu/config/gpu_switches.h` and `.cc`.

pub const GPU_RECENT_CRASH_COUNT: &str = "gpu-recent-crash-count";
pub const DISABLE_GPU_RASTERIZATION: &str = "disable-gpu-rasterization";
pub const DISABLE_MIPMAP_GENERATION: &str = "disable-mipmap-generation";
pub const ENABLE_GPU_RASTERIZATION: &str = "enable-gpu-rasterization";
pub const GPU_BLOCKLIST_TEST_GROUP: &str = "gpu-blocklist-test-group";
pub const GPU_DRIVER_BUG_LIST_TEST_GROUP: &str = "gpu-driver-bug-list-test-group";
pub const GPU_PREFERENCES: &str = "gpu-preferences";
pub const IGNORE_GPU_BLOCKLIST: &str = "ignore-gpu-blocklist";
pub const GPU_DISK_CACHE_SIZE_KB: &str = "gpu-disk-cache-size-kb";
pub const DISABLE_GPU_SHADER_DISK_CACHE: &str = "disable-gpu-shader-disk-cache";
pub const DISABLE_GPU_PROCESS_FOR_DX12_INFO_COLLECTION: &str =
    "disable-gpu-process-for-dx12-info-collection";
pub const ENABLE_WEBGL_DRAFT_EXTENSIONS: &str = "enable-webgl-draft-extensions";
pub const ENABLE_UNSAFE_WEBGPU: &str = "enable-unsafe-webgpu";
pub const FORCE_HIGH_PERFORMANCE_GPU: &str = "force-high-performance-gpu";
pub const ENABLE_WEBGPU_DEVELOPER_FEATURES: &str = "enable-webgpu-developer-features";
pub const ENABLE_DAWN_BACKEND_VALIDATION: &str = "enable-dawn-backend-validation";
pub const USE_WEBGPU_ADAPTER: &str = "use-webgpu-adapter";
pub const USE_WEBGPU_POWER_PREFERENCE: &str = "use-webgpu-power-preference";
pub const FORCE_WEBGPU_COMPAT: &str = "force-webgpu-compat";
pub const ENABLE_DAWN_FEATURES: &str = "enable-dawn-features";
pub const DISABLE_DAWN_FEATURES: &str = "disable-dawn-features";
pub const COLLECT_DAWN_INFO_EAGERLY: &str = "collect-dawn-info-eagerly";
pub const NO_DELAY_FOR_DX12_VULKAN_INFO_COLLECTION: &str =
    "no-delay-for-dx12-vulkan-info-collection";
pub const ENABLE_GPU_BLOCKED_TIME: &str = "enable-gpu-blocked-time";
pub const GPU_VENDOR_ID: &str = "gpu-vendor-id";
pub const GPU_DEVICE_ID: &str = "gpu-device-id";
pub const GPU_SUB_SYSTEM_ID: &str = "gpu-sub-system-id";
pub const GPU_REVISION: &str = "gpu-revision";
pub const GPU_DRIVER_VERSION: &str = "gpu-driver-version";
pub const ENABLE_VULKAN_PROTECTED_MEMORY: &str = "enable-vulkan-protected-memory";
pub const DISABLE_VULKAN_FALLBACK_TO_GL_FOR_TESTING: &str =
    "disable-vulkan-fallback-to-gl-for-testing";
pub const VULKAN_HEAP_MEMORY_LIMIT_MB: &str = "vulkan-heap-memory-limit-mb";
pub const VULKAN_SYNC_CPU_MEMORY_LIMIT_MB: &str = "vulkan-sync-cpu-memory-limit-mb";
pub const FORCE_BROWSER_CRASH_ON_GPU_CRASH: &str = "force-browser-crash-on-gpu-crash";
pub const GPU_WATCHDOG_TIMEOUT_SECONDS: &str = "gpu-watchdog-timeout-seconds";
pub const FORCE_SEPARATE_EGL_DISPLAY_FOR_WEBGL_TESTING: &str =
    "force-separate-egl-display-for-webgl-testing";
pub const SKIA_GRAPHITE_DAWN_BACKEND: &str = "skia-graphite-dawn-backend";
pub const SKIA_GRAPHITE_DAWN_BACKEND_D3D11: &str = "d3d11";
pub const SKIA_GRAPHITE_DAWN_BACKEND_D3D12: &str = "d3d12";
pub const SKIA_GRAPHITE_DAWN_BACKEND_METAL: &str = "metal";
pub const SKIA_GRAPHITE_DAWN_BACKEND_OPENGLES: &str = "opengles";
pub const SKIA_GRAPHITE_DAWN_BACKEND_SWIFTSHADER: &str = "swiftshader";
pub const SKIA_GRAPHITE_DAWN_BACKEND_VULKAN: &str = "vulkan";
pub const SKIA_GRAPHITE_VULKAN_BACKEND: &str = "skia-graphite-vulkan-backend";
pub const DISABLE_SKIA_GRAPHITE: &str = "disable-skia-graphite";
pub const ENABLE_SKIA_GRAPHITE: &str = "enable-skia-graphite";
pub const DISABLE_SKIA_GRAPHITE_PRECOMPILATION: &str = "disable-skia-graphite-precompilation";
pub const ENABLE_SKIA_GRAPHITE_PRECOMPILATION: &str = "enable-skia-graphite-precompilation";
pub const ENABLE_GPU_MAIN_TIME_KEEPER_METRICS: &str = "enable-gpu-main-time-keeper-metrics";
pub const SUPPRESS_PERFORMANCE_LOGS: &str = "suppress-performance-logs";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names_match_cpp_strings() {
        assert_eq!(GPU_RECENT_CRASH_COUNT, "gpu-recent-crash-count");
        assert_eq!(GPU_DISK_CACHE_SIZE_KB, "gpu-disk-cache-size-kb");
        assert_eq!(SKIA_GRAPHITE_DAWN_BACKEND_D3D11, "d3d11");
        assert_eq!(SKIA_GRAPHITE_DAWN_BACKEND_SWIFTSHADER, "swiftshader");
        assert_eq!(SUPPRESS_PERFORMANCE_LOGS, "suppress-performance-logs");
    }
}
