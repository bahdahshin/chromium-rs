// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/config/gpu_preferences.h` and `.cc`.
//!
//! `ToSwitchValue` and `FromSwitchValue` are not here: they need the mojo
//! serializer of `gpu.mojom.GpuPreferences`, which no crate has yet.
//! `base::SysInfo::IsLowEndDevice` is only used on Android and is not here.

use std::collections::VecDeque;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::strings::string_to_int;

use crate::gpu_finch_features::AGGRESSIVE_SHADER_CACHE_LIMITS;
use crate::gpu_switches::GPU_DISK_CACHE_SIZE_KB;

/// `kDefaultMaxProgramCacheMemoryBytes` on Linux (Android uses 2 MiB).
pub const DEFAULT_MAX_PROGRAM_CACHE_MEMORY_BYTES: usize = 6 * 1024 * 1024;

/// `gpu::VulkanImplementationName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum VulkanImplementationName {
    #[default]
    None = 0,
    Native = 1,
    /// Cannot be overridden by the GPU blocklist.
    ForcedNative = 2,
    Swiftshader = 3,
}

impl VulkanImplementationName {
    /// `kLast`.
    pub const LAST: VulkanImplementationName = VulkanImplementationName::Swiftshader;
}

/// `gpu::WebGPUAdapterName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum WebGPUAdapterName {
    #[default]
    Default = 0,
    D3D11 = 1,
    OpenGLES = 2,
    SwiftShader = 3,
}

/// `gpu::WebGPUPowerPreference`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum WebGPUPowerPreference {
    /// No explicit power preference.
    #[default]
    None = 0,
    /// Chooses the preferred adapter when GPUPowerPreference is not given.
    /// Has no impact when GPUPowerPreference is given.
    DefaultLowPower = 1,
    DefaultHighPerformance = 2,
    /// Chooses the forced adapter regardless of whether GPUPowerPreference is
    /// set or not.
    ForceLowPower = 3,
    ForceHighPerformance = 4,
}

/// `gpu::GrContextType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum GrContextType {
    None,
    /// Ganesh.
    #[default]
    Gl,
    /// Ganesh.
    Vulkan,
    GraphiteDawn,
    GraphiteVulkan,
}

/// `gpu::GrContextTypeToString`.
pub fn gr_context_type_to_string(type_: GrContextType) -> String {
    let name: &str = match type_ {
        GrContextType::None => "None",
        GrContextType::Gl => "GaneshGL",
        GrContextType::Vulkan => "GaneshVulkan",
        GrContextType::GraphiteDawn => "GraphiteDawn",
        GrContextType::GraphiteVulkan => "GraphiteVulkan",
    };
    name.to_owned()
}

/// `gpu::SkiaBackendType`. Value 8 is deprecated and not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum SkiaBackendType {
    Unknown = 0,
    None = 1,
    GaneshGL = 2,
    GaneshVulkan = 3,
    GraphiteDawnVulkan = 4,
    GraphiteDawnMetal = 5,
    GraphiteDawnD3D11 = 6,
    GraphiteDawnD3D12 = 7,
    GraphiteDawnOpenGLES = 9,
    GraphiteVulkan = 10,
}

impl SkiaBackendType {
    /// `kMaxValue`.
    pub const MAX_VALUE: SkiaBackendType = SkiaBackendType::GraphiteVulkan;
}

/// `gpu::SkiaBackendTypeToString`.
pub fn skia_backend_type_to_string(type_: SkiaBackendType) -> String {
    let name: &str = match type_ {
        SkiaBackendType::Unknown => "Unknown",
        SkiaBackendType::None => "None",
        SkiaBackendType::GaneshGL => "GaneshGL",
        SkiaBackendType::GaneshVulkan => "GaneshVulkan",
        SkiaBackendType::GraphiteDawnVulkan => "GraphiteDawnVulkan",
        SkiaBackendType::GraphiteDawnMetal => "GraphiteDawnMetal",
        SkiaBackendType::GraphiteDawnD3D11 => "GraphiteDawnD3D11",
        SkiaBackendType::GraphiteDawnD3D12 => "GraphiteDawnD3D12",
        SkiaBackendType::GraphiteDawnOpenGLES => "GraphiteDawnOpenGLES",
        SkiaBackendType::GraphiteVulkan => "GraphiteVulkan",
    };
    name.to_owned()
}

/// `gpu::DawnBackendValidationLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum DawnBackendValidationLevel {
    #[default]
    Disabled = 0,
    Partial = 1,
    Full = 2,
}

/// `gpu::GpuPreferences`. The field names are the C++ names. See each field's
/// comment for the C++ source.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuPreferences {
    // Settings from content/public/common/content_switches.h.
    /// Disables hardware acceleration of video decode, where available.
    pub disable_accelerated_video_decode: bool,
    /// Disables hardware acceleration of video encode, where available.
    pub disable_accelerated_video_encode: bool,
    /// Causes the GPU process to display a dialog on launch.
    pub gpu_startup_dialog: bool,
    /// Disables the thread that crashes the GPU process if it stops responding
    /// to messages.
    pub disable_gpu_watchdog: bool,
    /// Starts the GPU sandbox before creating a GL context.
    pub gpu_sandbox_start_early: bool,
    /// Enables using CODECAPI_AVLowLatencyMode. Windows only.
    pub enable_low_latency_dxva: bool,
    /// Enables support for outputting NV12 video frames. Windows only.
    pub enable_nv12_dxgi_video: bool,
    /// Disables the use of a 3D software rasterizer, for example, SwiftShader.
    pub disable_software_rasterizer: bool,
    pub log_gpu_control_list_decisions: bool,

    // Settings from gpu/command_buffer/service/gpu_switches.cc.
    /// Always return success when compiling a shader. Linking will still fail.
    pub compile_shader_always_succeeds: bool,
    /// Disable the GL error log limit.
    pub disable_gl_error_limit: bool,
    /// Disable the GLSL translator.
    pub disable_glsl_translator: bool,
    /// Turn off user-defined name hashing in shaders.
    pub disable_shader_name_hashing: bool,
    /// Turn on logging GPU commands.
    pub enable_gpu_command_logging: bool,
    /// Turn on calling GL Error after every command.
    pub enable_gpu_debugging: bool,
    /// Enable GPU service logging.
    pub enable_gpu_service_logging_gpu: bool,
    /// Enable logging of GPU driver debug messages.
    pub enable_gpu_driver_debug_logging: bool,
    /// Enforce GL minimums.
    pub enforce_gl_minimums: bool,
    /// Sets the maximum discardable cache size limit for GPU resources.
    pub force_gpu_mem_discardable_limit_bytes: u32,
    /// Sets maximum texture size.
    pub force_max_texture_size: u32,
    /// Sets the maximum size of the in-memory GPU program cache, in bytes.
    pub gpu_program_cache_size: usize,
    /// Disables the GPU shader on disk cache.
    pub disable_gpu_shader_disk_cache: bool,
    /// Simulates shared textures when share groups are not available.
    pub enable_threaded_texture_mailboxes: bool,
    /// Include ANGLE's intermediate representation (AST) output in shader
    /// compilation info logs.
    pub gl_shader_interm_output: bool,

    // Settings from gpu/config/gpu_switches.h.
    /// An additional Graphite precompilation control that only enables
    /// precompilation when not testing.
    pub perform_graphite_precompilation: bool,

    // Settings from ui/gl/gl_switches.h.
    /// Turns on GPU logging (debug build only).
    pub enable_gpu_service_logging: bool,
    /// Turns on calling TRACE for every GL call.
    pub enable_gpu_service_tracing: bool,
    /// Use the pass-through command decoder, skipping all validation and state
    /// tracking.
    pub use_passthrough_cmd_decoder: bool,
    /// The Skia rendering backend to use. Set by the browser based on gpu_mode.
    /// The GPU process may downgrade this after consulting the blocklist.
    pub gr_context_type: GrContextType,
    /// Ordered fallback GrContextTypes to try if `gr_context_type` is
    /// unavailable. The front is the next to try.
    pub fallback_gr_context_types: VecDeque<GrContextType>,

    // Settings from gpu/config/gpu_switches.h.
    /// Ignores the entire GPU blocklist.
    pub ignore_gpu_blocklist: bool,
    /// GPU blocklist entries to be ignored. If this is non-empty then
    /// `ignore_gpu_blocklist` will be false.
    pub ignored_gpu_blocklist_entries: Vec<u32>,
    /// Start the watchdog suspended, as the app is already backgrounded and
    /// won't send a background/suspend signal.
    pub watchdog_starts_backgrounded: bool,

    // Settings from gpu/command_buffer/service/gpu_switches.h.
    /// Use Vulkan for rasterization and display compositing.
    pub use_vulkan: VulkanImplementationName,
    /// Enable WebGPU on Vulkan via GL interop. Not serialized: it is accessed
    /// only in the GPU process.
    pub enable_webgpu_on_vk_via_gl_interop: bool,
    /// Enable using Vulkan protected memory.
    pub enable_vulkan_protected_memory: bool,
    /// Use Vulkan VK_KHR_surface for presenting.
    pub disable_vulkan_surface: bool,
    /// If Vulkan initialization has failed, do not fall back to GL. This is for
    /// testing, to detect regressions which crash Vulkan.
    pub disable_vulkan_fallback_to_gl_for_testing: bool,
    /// Heap memory limit for Vulkan. Allocations fail when this limit is
    /// reached for a heap.
    pub vulkan_heap_memory_limit: u32,
    /// Sync CPU memory limit for Vulkan. Submission of GPU work is synchronized
    /// with the CPU, to free released memory immediately when this limit is
    /// reached.
    pub vulkan_sync_cpu_memory_limit: u32,

    // Settings from cc/base/switches.h.
    /// Enable the GPU benchmarking extension. Used by tests only.
    pub enable_gpu_benchmarking_extension: bool,
    /// Enable the WebGPU command buffer.
    pub enable_webgpu: bool,
    /// Enable usage of unsafe WebGPU features.
    pub enable_unsafe_webgpu: bool,
    /// Enable usage of WebGPU features intended only for development.
    pub enable_webgpu_developer_features: bool,
    /// Enable usage of experimental WebGPU features that would eventually land
    /// in the WebGPU spec.
    pub enable_webgpu_experimental_features: bool,
    /// Enable validation layers in Dawn backends.
    pub enable_dawn_backend_validation: DawnBackendValidationLevel,
    /// The adapter to use for WebGPU content.
    pub use_webgpu_adapter: WebGPUAdapterName,
    /// The adapter selecting strategy related to GPUPowerPreference.
    pub use_webgpu_power_preference: WebGPUPowerPreference,
    /// Force the use of WebGPU Compatibility mode for all WebGPU content.
    pub force_webgpu_compat: bool,
    /// The Dawn features (toggles) enabled on the creation of Dawn devices.
    pub enabled_dawn_features_list: Vec<String>,
    /// The Dawn features (toggles) disabled on the creation of Dawn devices.
    pub disabled_dawn_features_list: Vec<String>,
    /// Enable measuring blocked time on the GPU main thread.
    pub enable_gpu_blocked_time_metric: bool,
    /// Enable collecting perf data for device categorization. Currently only
    /// enabled on Windows, for the info collection GPU process.
    pub enable_perf_data_collection: bool,

    // Settings from ui/gfx/switches.h.
    /// Enable native CPU-mappable GPU memory buffer support on Linux.
    pub enable_native_gpu_memory_buffers: bool,
    /// Disables OOP-R debug crash dumps.
    pub disable_oopr_debug_crash_dump: bool,
    /// Forces the use of a separate EGL display for WebGL contexts, even when
    /// one GPU is used.
    pub force_separate_egl_display_for_webgl_testing: bool,
    // The C++ `message_pump_type` field (IS_OZONE) is not here: no crate has
    // `base::MessagePumpType` yet.
}

impl Default for GpuPreferences {
    /// `GpuPreferences::GpuPreferences()`.
    fn default() -> Self {
        GpuPreferences {
            disable_accelerated_video_decode: false,
            disable_accelerated_video_encode: false,
            gpu_startup_dialog: false,
            disable_gpu_watchdog: false,
            gpu_sandbox_start_early: false,
            enable_low_latency_dxva: true,
            enable_nv12_dxgi_video: false,
            disable_software_rasterizer: false,
            log_gpu_control_list_decisions: false,
            compile_shader_always_succeeds: false,
            disable_gl_error_limit: false,
            disable_glsl_translator: false,
            disable_shader_name_hashing: false,
            enable_gpu_command_logging: false,
            enable_gpu_debugging: false,
            enable_gpu_service_logging_gpu: false,
            enable_gpu_driver_debug_logging: false,
            enforce_gl_minimums: false,
            force_gpu_mem_discardable_limit_bytes: 0,
            force_max_texture_size: 0,
            gpu_program_cache_size: DEFAULT_MAX_PROGRAM_CACHE_MEMORY_BYTES,
            disable_gpu_shader_disk_cache: false,
            enable_threaded_texture_mailboxes: false,
            gl_shader_interm_output: false,
            perform_graphite_precompilation: false,
            enable_gpu_service_logging: false,
            enable_gpu_service_tracing: false,
            use_passthrough_cmd_decoder: false,
            gr_context_type: GrContextType::Gl,
            fallback_gr_context_types: VecDeque::new(),
            ignore_gpu_blocklist: false,
            ignored_gpu_blocklist_entries: Vec::new(),
            watchdog_starts_backgrounded: false,
            use_vulkan: VulkanImplementationName::None,
            enable_webgpu_on_vk_via_gl_interop: false,
            enable_vulkan_protected_memory: false,
            disable_vulkan_surface: false,
            disable_vulkan_fallback_to_gl_for_testing: false,
            vulkan_heap_memory_limit: 0,
            vulkan_sync_cpu_memory_limit: 0,
            enable_gpu_benchmarking_extension: false,
            enable_webgpu: false,
            enable_unsafe_webgpu: false,
            enable_webgpu_developer_features: false,
            enable_webgpu_experimental_features: false,
            enable_dawn_backend_validation: DawnBackendValidationLevel::Disabled,
            use_webgpu_adapter: WebGPUAdapterName::Default,
            use_webgpu_power_preference: WebGPUPowerPreference::None,
            force_webgpu_compat: false,
            enabled_dawn_features_list: Vec::new(),
            disabled_dawn_features_list: Vec::new(),
            enable_gpu_blocked_time_metric: false,
            enable_perf_data_collection: false,
            enable_native_gpu_memory_buffers: false,
            disable_oopr_debug_crash_dump: false,
            force_separate_egl_display_for_webgl_testing: false,
        }
    }
}

/// `GetCustomGpuCacheSizeBytesIfExists`: the size in bytes of the cache given
/// by a switch in KB, or 0 when the switch is missing or not a number.
///
/// The multiplication by 1024 wraps on overflow, as the C++ `size_t` does.
fn get_custom_gpu_cache_size_bytes_if_exists(
    command_line: &CommandLine,
    switch_string: &str,
) -> usize {
    if command_line.has_switch(switch_string) {
        if let Some(cache_size) = string_to_int::<usize>(command_line.switch_value(switch_string)) {
            return cache_size.wrapping_mul(1024); // Bytes
        }
    }
    0
}

/// `gpu::GetDefaultGpuDiskCacheSize`, for Linux and ChromeOS.
pub fn get_default_gpu_disk_cache_size(
    command_line: &CommandLine,
    features: &FeatureList,
) -> usize {
    let custom_cache_size =
        get_custom_gpu_cache_size_bytes_if_exists(command_line, GPU_DISK_CACHE_SIZE_KB);
    let mut cache_size = if custom_cache_size != 0 {
        custom_cache_size
    } else {
        DEFAULT_MAX_PROGRAM_CACHE_MEMORY_BYTES
    };
    if features.is_enabled(&AGGRESSIVE_SHADER_CACHE_LIMITS) {
        cache_size = cache_size.wrapping_mul(2);
    }
    cache_size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_preferences_match_cpp_defaults() {
        let prefs = GpuPreferences::default();
        assert!(prefs.enable_low_latency_dxva);
        assert_eq!(prefs.gpu_program_cache_size, 6 * 1024 * 1024);
        assert_eq!(prefs.gr_context_type, GrContextType::Gl);
        assert_eq!(prefs.use_vulkan, VulkanImplementationName::None);
        assert_eq!(prefs.use_webgpu_adapter, WebGPUAdapterName::Default);
        assert_eq!(
            prefs.use_webgpu_power_preference,
            WebGPUPowerPreference::None
        );
        assert_eq!(
            prefs.enable_dawn_backend_validation,
            DawnBackendValidationLevel::Disabled
        );
        assert!(prefs.fallback_gr_context_types.is_empty());
    }

    #[test]
    fn enum_values_and_last_constants() {
        assert_eq!(VulkanImplementationName::LAST as u32, 3);
        assert_eq!(SkiaBackendType::MAX_VALUE as u32, 10);
        assert_eq!(SkiaBackendType::GraphiteDawnOpenGLES as u32, 9);
        assert_eq!(WebGPUPowerPreference::ForceHighPerformance as u32, 4);
    }

    #[test]
    fn gr_context_type_strings() {
        assert_eq!(gr_context_type_to_string(GrContextType::None), "None");
        assert_eq!(gr_context_type_to_string(GrContextType::Gl), "GaneshGL");
        assert_eq!(
            gr_context_type_to_string(GrContextType::Vulkan),
            "GaneshVulkan"
        );
        assert_eq!(
            gr_context_type_to_string(GrContextType::GraphiteDawn),
            "GraphiteDawn"
        );
        assert_eq!(
            gr_context_type_to_string(GrContextType::GraphiteVulkan),
            "GraphiteVulkan"
        );
    }

    #[test]
    fn skia_backend_type_strings() {
        assert_eq!(
            skia_backend_type_to_string(SkiaBackendType::Unknown),
            "Unknown"
        );
        assert_eq!(
            skia_backend_type_to_string(SkiaBackendType::GaneshGL),
            "GaneshGL"
        );
        assert_eq!(
            skia_backend_type_to_string(SkiaBackendType::GraphiteDawnD3D12),
            "GraphiteDawnD3D12"
        );
        assert_eq!(
            skia_backend_type_to_string(SkiaBackendType::GraphiteDawnOpenGLES),
            "GraphiteDawnOpenGLES"
        );
        assert_eq!(
            skia_backend_type_to_string(SkiaBackendType::GraphiteVulkan),
            "GraphiteVulkan"
        );
    }

    #[test]
    fn default_disk_cache_size_without_switch() {
        let command_line = CommandLine::from_argv(["chrome"]);
        let features = FeatureList::default();
        assert_eq!(
            get_default_gpu_disk_cache_size(&command_line, &features),
            6 * 1024 * 1024
        );
    }

    #[test]
    fn default_disk_cache_size_with_switch_and_aggressive_limits() {
        let command_line = CommandLine::from_argv(["chrome", "--gpu-disk-cache-size-kb=1000"]);
        let mut features = FeatureList::default();
        assert_eq!(
            get_default_gpu_disk_cache_size(&command_line, &features),
            1_024_000
        );
        features.set_enabled(&AGGRESSIVE_SHADER_CACHE_LIMITS, true);
        assert_eq!(
            get_default_gpu_disk_cache_size(&command_line, &features),
            2_048_000
        );
    }

    #[test]
    fn default_disk_cache_size_ignores_zero_and_invalid_values() {
        let features = FeatureList::default();
        let zero = CommandLine::from_argv(["chrome", "--gpu-disk-cache-size-kb=0"]);
        assert_eq!(
            get_default_gpu_disk_cache_size(&zero, &features),
            6 * 1024 * 1024
        );
        let invalid = CommandLine::from_argv(["chrome", "--gpu-disk-cache-size-kb=abc"]);
        assert_eq!(
            get_default_gpu_disk_cache_size(&invalid, &features),
            6 * 1024 * 1024
        );
    }

    #[test]
    fn default_disk_cache_size_wraps_on_overflow() {
        // 2^54 KB * 1024 wraps to 0 in 64-bit size_t. C++ then sees a zero
        // custom size and uses the default. The Rust port does the same.
        let command_line =
            CommandLine::from_argv(["chrome", "--gpu-disk-cache-size-kb=18014398509481984"]);
        let features = FeatureList::default();
        assert_eq!(
            get_default_gpu_disk_cache_size(&command_line, &features),
            6 * 1024 * 1024
        );
    }
}
