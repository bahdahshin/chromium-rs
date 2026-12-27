// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of gpu/command_buffer/service/service_utils.{h,cc}.
//!
//! The C++ reads the global `base::FeatureList` and some build flags. Here
//! they are passed in: the features in a [`GpuEnv`], the Vulkan state in
//! [`VulkanFeatures`] (`features::IsUsingVulkan()` and the `kVulkan` feature
//! of ui/gl are in no crate), and the `ContextGroup` accessor in
//! [`ContextGroupInfo`].
//!
//! Logging with `DLOG(ERROR)` and `LOG(ERROR)` is not ported. It does not
//! change any result.

use std::collections::VecDeque;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use gpu_command_buffer_s3::context_creation_attribs::{
    is_webgl1_or_es2_context_type, is_webgl2_or_es3_context_type, is_webgl_context_type,
    ContextType,
};
use gpu_command_buffer_s3::gpu_switches as gles2_switches;
use gpu_config_s1::gpu_driver_bug_workarounds::GpuDriverBugWorkarounds;
use gpu_config_s1::gpu_finch_features as features;
use gpu_config_s1::gpu_preferences::{
    DawnBackendValidationLevel, GpuPreferences, GrContextType, VulkanImplementationName,
    WebGPUAdapterName, WebGPUPowerPreference,
};
use gpu_config_s1::gpu_switches as config_switches;
use ui_gl_s1::gl_context::GlContextAttribs;
use ui_gl_s1::gl_switches;
use ui_gl_s1::gpu_preference::GpuPreference;
use ui_gl_s4::gl_features;

pub use crate::memory_limit::{MemoryLimit, MemoryPressureLevel};

/// `kGpuChannelManagerMemoryConsumerName`.
pub const GPU_CHANNEL_MANAGER_MEMORY_CONSUMER_NAME: &str = "GpuChannelManager";

/// The Vulkan state that the C++ reads from `features::IsUsingVulkan()` and
/// from the `kVulkan` feature. Both are in ui/gl, which no crate has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VulkanFeatures {
    /// `features::IsUsingVulkan()`.
    pub using_vulkan: bool,
    /// Whether the `kVulkan` feature was enabled from the command line
    /// (`IsFeatureOverriddenFromCommandLine(kVulkan, OVERRIDE_ENABLE_FEATURE)`).
    pub forced_by_command_line: bool,
}

/// The `ContextGroup` accessor that the C++ calls. `ContextGroup` is in no crate.
pub trait ContextGroupInfo {
    /// `ContextGroup::use_passthrough_cmd_decoder()`.
    fn use_passthrough_cmd_decoder(&self) -> bool;
}

/// Platform of the `IsSkiaGraphiteEnabled` checks. Only the Linux and ChromeOS
/// branches are ported.
pub use gpu_config_s1::gpu_finch_features::Platform;
pub use gpu_config_s1::gpu_finch_features::SkiaGraphiteParamsState;

/// What the parsing functions read from the process: the features and build
/// settings.
pub struct GpuEnv {
    /// The features that the C++ reads with `base::FeatureList::IsEnabled`.
    pub features: FeatureList,
    pub vulkan: VulkanFeatures,
    pub platform: Platform,
    /// `BUILDFLAG(SKIA_USE_DAWN)`.
    pub skia_use_dawn: bool,
    /// The state of the Skia Graphite parameters, which `IsSkiaGraphiteEnabled`
    /// fills in.
    pub skia_graphite: SkiaGraphiteParamsState,
}

impl GpuEnv {
    pub fn new(
        features: FeatureList,
        vulkan: VulkanFeatures,
        platform: Platform,
        skia_use_dawn: bool,
    ) -> Self {
        GpuEnv {
            features,
            vulkan,
            platform,
            skia_use_dawn,
            skia_graphite: SkiaGraphiteParamsState::new(),
        }
    }
}

/// Parses an unsigned 32-bit number the way `base::StringToUint` does, including
/// the value it writes when the parse fails. It accepts a leading `+` and not a
/// leading `-`. Leading whitespace makes the result invalid, but the number
/// is still parsed. Digits are parsed up to the first bad character, which
/// gives a partial value with `false`. Overflow gives `u32::MAX` with `false`.
/// Returns `(value, valid)`.
pub fn string_to_uint(text: &str) -> (u32, bool) {
    let bytes = text.as_bytes();
    let mut begin = 0;
    let mut has_leading_whitespace = false;
    // base::IsAsciiWhitespace: the same set as `is_ascii_whitespace`, plus the
    // vertical tab (0x0B), which Rust's version leaves out.
    while begin < bytes.len() && is_base_ascii_whitespace(bytes[begin]) {
        has_leading_whitespace = true;
        begin += 1;
    }
    if begin < bytes.len() && bytes[begin] == b'-' {
        // An unsigned type cannot parse a negative number.
        return (0, false);
    }
    if begin < bytes.len() && bytes[begin] == b'+' {
        begin += 1;
    }
    let (value, valid) = parse_digits(&bytes[begin..]);
    (value, valid && !has_leading_whitespace)
}

/// `base::IsAsciiWhitespace`: space, tab, LF, VT, FF and CR.
fn is_base_ascii_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

fn parse_digits(digits: &[u8]) -> (u32, bool) {
    if digits.is_empty() {
        return (0, false);
    }
    let mut value: u32 = 0;
    for (position, &byte) in digits.iter().enumerate() {
        if !byte.is_ascii_digit() {
            return (value, false);
        }
        let digit = u32::from(byte - b'0');
        if position > 0 {
            // C++ CheckBounds: the next digit must not overflow.
            if value > u32::MAX / 10 || (value == u32::MAX / 10 && digit > u32::MAX % 10) {
                return (u32::MAX, false);
            }
            value *= 10;
        }
        value += digit;
    }
    (value, true)
}

/// `GetUintFromSwitch`. The value is written even when the parse fails, as the
/// C++ does. Returns false if the switch is not set or the parse failed.
fn get_uint_from_switch(command_line: &CommandLine, switch_string: &str, value: &mut u32) -> bool {
    if !command_line.has_switch(switch_string) {
        return false;
    }
    let (parsed, valid) = string_to_uint(command_line.switch_value(switch_string));
    *value = parsed;
    valid
}

fn parse_vulkan_implementation_name(
    command_line: &CommandLine,
    vulkan: &VulkanFeatures,
) -> VulkanImplementationName {
    if command_line.has_switch(gles2_switches::USE_VULKAN) {
        let value = command_line.switch_value(gles2_switches::USE_VULKAN);
        if value.is_empty() || value == gles2_switches::VULKAN_IMPLEMENTATION_NAME_NATIVE {
            return VulkanImplementationName::ForcedNative;
        } else if value == gles2_switches::VULKAN_IMPLEMENTATION_NAME_SWIFTSHADER {
            return VulkanImplementationName::Swiftshader;
        }
    }
    if vulkan.using_vulkan {
        // If the vulkan feature is enabled from the command line, Vulkan is used
        // even if it is blocklisted.
        return if vulkan.forced_by_command_line {
            VulkanImplementationName::ForcedNative
        } else {
            VulkanImplementationName::Native
        };
    }
    // GrContext is not going to use Vulkan.
    VulkanImplementationName::None
}

fn parse_webgpu_adapter_name(command_line: &CommandLine) -> WebGPUAdapterName {
    if command_line.has_switch(config_switches::USE_WEBGPU_ADAPTER) {
        let value = command_line.switch_value(config_switches::USE_WEBGPU_ADAPTER);
        match value {
            "" | "default" => return WebGPUAdapterName::Default,
            "d3d11" => return WebGPUAdapterName::D3D11,
            "opengles" => return WebGPUAdapterName::OpenGLES,
            "swiftshader" => return WebGPUAdapterName::SwiftShader,
            _ => {}
        }
    }
    WebGPUAdapterName::Default
}

fn parse_webgpu_power_preference(command_line: &CommandLine) -> WebGPUPowerPreference {
    if command_line.has_switch(config_switches::USE_WEBGPU_POWER_PREFERENCE) {
        let value = command_line.switch_value(config_switches::USE_WEBGPU_POWER_PREFERENCE);
        match value {
            "" | "none" => return WebGPUPowerPreference::None,
            "default-low-power" => return WebGPUPowerPreference::DefaultLowPower,
            "default-high-performance" => return WebGPUPowerPreference::DefaultHighPerformance,
            "force-low-power" => return WebGPUPowerPreference::ForceLowPower,
            "force-high-performance" => return WebGPUPowerPreference::ForceHighPerformance,
            _ => {}
        }
    }
    WebGPUPowerPreference::None
}

/// `GenerateGLContextAttribsForDecoder`.
pub fn generate_gl_context_attribs_for_decoder(
    context_type: ContextType,
    gpu_preference: GpuPreference,
    context_group: &dyn ContextGroupInfo,
) -> GlContextAttribs {
    let mut attribs = GlContextAttribs {
        gpu_preference,
        ..GlContextAttribs::default()
    };
    if context_group.use_passthrough_cmd_decoder() {
        attribs.webgl_compatibility_context = is_webgl_context_type(context_type);
        attribs.enable_all_extensions = false;
        attribs.hardened_context = !attribs.webgl_compatibility_context;
        // Always use the global texture and semaphore share group for the
        // passthrough command decoder.
        attribs.global_texture_share_group = true;
        attribs.global_semaphore_share_group = true;
        attribs.robust_resource_initialization = true;
        attribs.robust_buffer_access = true;
        attribs.allow_client_arrays = false;
        // Request a specific context version instead of always 3.0.
        if is_webgl2_or_es3_context_type(context_type) {
            attribs.client_major_es_version = 3;
            attribs.client_minor_es_version = 0;
            attribs.allow_es_version_fallback = false;
        } else {
            debug_assert!(is_webgl1_or_es2_context_type(context_type));
            attribs.client_major_es_version = 2;
            attribs.client_minor_es_version = 0;
            attribs.allow_es_version_fallback = false;
        }
    } else {
        attribs.client_major_es_version = 3;
        attribs.client_minor_es_version = 0;
    }
    attribs
}

/// `GenerateGLContextAttribsForCompositor`.
pub fn generate_gl_context_attribs_for_compositor(
    use_passthrough_cmd_decoder: bool,
    features: &FeatureList,
) -> GlContextAttribs {
    let mut attribs = GlContextAttribs::default();
    if use_passthrough_cmd_decoder {
        // Always use the global texture and semaphore share group for the
        // passthrough command decoder.
        attribs.global_texture_share_group = true;
        attribs.global_semaphore_share_group = true;
        attribs.passthrough_shaders = gl_features::is_angle_passthrough_shaders_allowed(features);
        // Disable resource initialization and buffer bounds checks for trusted
        // contexts.
        attribs.robust_resource_initialization = false;
        attribs.robust_buffer_access = false;
        attribs.allow_client_arrays = true;
    }
    attribs.client_major_es_version = 3;
    attribs.client_minor_es_version = 0;
    attribs
}

/// `UsePassthroughCommandDecoder`: `gl::UsePassthroughCommandDecoder` with the
/// value of the feature and the build flag.
pub fn use_passthrough_command_decoder(command_line: &CommandLine, features: &FeatureList) -> bool {
    ui_gl_s1::gl_utils::use_passthrough_command_decoder(
        command_line,
        gl_features::use_passthrough_command_decoder(features),
        gl_features::ENABLE_VALIDATING_COMMAND_DECODER,
    )
}

/// `ParseGpuPreferences`.
pub fn parse_gpu_preferences(command_line: &CommandLine, env: &mut GpuEnv) -> GpuPreferences {
    let has = |name: &str| command_line.has_switch(name);
    let mut gpu_preferences = GpuPreferences {
        compile_shader_always_succeeds: has(gles2_switches::COMPILE_SHADER_ALWAYS_SUCCEEDS),
        disable_gl_error_limit: has(gles2_switches::DISABLE_GL_ERROR_LIMIT),
        disable_glsl_translator: has(gles2_switches::DISABLE_GLSL_TRANSLATOR),
        disable_shader_name_hashing: has(gles2_switches::DISABLE_SHADER_NAME_HASHING),
        enable_gpu_command_logging: has(gles2_switches::ENABLE_GPU_COMMAND_LOGGING),
        enable_gpu_debugging: has(gles2_switches::ENABLE_GPU_DEBUGGING),
        enable_gpu_service_logging_gpu: has(gles2_switches::ENABLE_GPU_SERVICE_LOGGING_GPU),
        enable_gpu_driver_debug_logging: has(gles2_switches::ENABLE_GPU_DRIVER_DEBUG_LOGGING),
        enforce_gl_minimums: has(gles2_switches::ENFORCE_GL_MINIMUMS),
        ..GpuPreferences::default()
    };

    // The values below are written even when the parse fails, as the C++ does,
    // and multiplied only when it succeeds.
    if has(gles2_switches::FORCE_GPU_MEM_DISCARDABLE_LIMIT_MB) {
        let mut limit_mb = 0;
        if get_uint_from_switch(
            command_line,
            gles2_switches::FORCE_GPU_MEM_DISCARDABLE_LIMIT_MB,
            &mut limit_mb,
        ) {
            limit_mb = limit_mb.wrapping_mul(1024 * 1024);
        }
        gpu_preferences.force_gpu_mem_discardable_limit_bytes = limit_mb;
    }

    get_uint_from_switch(
        command_line,
        gles2_switches::FORCE_MAX_TEXTURE_SIZE,
        &mut gpu_preferences.force_max_texture_size,
    );

    if has(gles2_switches::GPU_PROGRAM_CACHE_SIZE_KB) {
        let mut cache_size_kb = 0;
        if get_uint_from_switch(
            command_line,
            gles2_switches::GPU_PROGRAM_CACHE_SIZE_KB,
            &mut cache_size_kb,
        ) {
            // The C++ field is uint32_t, so the multiplication wraps.
            cache_size_kb = cache_size_kb.wrapping_mul(1024);
        }
        gpu_preferences.gpu_program_cache_size = cache_size_kb as usize;
    }

    gpu_preferences.disable_gpu_shader_disk_cache =
        has(config_switches::DISABLE_GPU_SHADER_DISK_CACHE);
    gpu_preferences.enable_threaded_texture_mailboxes =
        has(gles2_switches::ENABLE_THREADED_TEXTURE_MAILBOXES);
    gpu_preferences.gl_shader_interm_output = has(gles2_switches::GL_SHADER_INTERM_OUTPUT);
    gpu_preferences.enable_gpu_service_logging = has(gl_switches::ENABLE_GPU_SERVICE_LOGGING);
    gpu_preferences.enable_gpu_service_tracing = has(gl_switches::ENABLE_GPU_SERVICE_TRACING);
    gpu_preferences.use_passthrough_cmd_decoder =
        use_passthrough_command_decoder(command_line, &env.features);

    if has(config_switches::IGNORE_GPU_BLOCKLIST) {
        let value = command_line.switch_value(config_switches::IGNORE_GPU_BLOCKLIST);
        if value.is_empty() {
            gpu_preferences.ignore_gpu_blocklist = true;
        } else {
            // Pieces are trimmed, and the empty ones are dropped.
            let pieces: Vec<&str> = value
                .split(',')
                .map(chromium_base::strings::trim_ascii_whitespace)
                .filter(|piece| !piece.is_empty())
                .collect();
            let mut ignored_entries = Vec::new();
            let mut success = true;
            for piece in pieces {
                match string_to_uint(piece) {
                    (entry_id, true) => ignored_entries.push(entry_id),
                    _ => {
                        success = false;
                        break;
                    }
                }
            }
            if success {
                gpu_preferences.ignored_gpu_blocklist_entries = ignored_entries;
            }
        }
    }

    gpu_preferences.enable_webgpu = has(config_switches::ENABLE_UNSAFE_WEBGPU)
        || env.features.is_enabled(&features::WEBGPU_SERVICE);
    gpu_preferences.enable_unsafe_webgpu = has(config_switches::ENABLE_UNSAFE_WEBGPU);
    gpu_preferences.enable_webgpu_developer_features =
        has(config_switches::ENABLE_WEBGPU_DEVELOPER_FEATURES);
    gpu_preferences.use_webgpu_adapter = parse_webgpu_adapter_name(command_line);
    gpu_preferences.use_webgpu_power_preference = parse_webgpu_power_preference(command_line);
    gpu_preferences.force_webgpu_compat = has(config_switches::FORCE_WEBGPU_COMPAT);

    if has(config_switches::ENABLE_DAWN_BACKEND_VALIDATION) {
        match command_line.switch_value(config_switches::ENABLE_DAWN_BACKEND_VALIDATION) {
            "" | "full" => {
                gpu_preferences.enable_dawn_backend_validation = DawnBackendValidationLevel::Full;
            }
            "partial" => {
                gpu_preferences.enable_dawn_backend_validation =
                    DawnBackendValidationLevel::Partial;
            }
            _ => {}
        }
    }

    if has(config_switches::ENABLE_DAWN_FEATURES) {
        gpu_preferences.enabled_dawn_features_list =
            split_keep_all(command_line.switch_value(config_switches::ENABLE_DAWN_FEATURES));
    }
    if has(config_switches::DISABLE_DAWN_FEATURES) {
        gpu_preferences.disabled_dawn_features_list =
            split_keep_all(command_line.switch_value(config_switches::DISABLE_DAWN_FEATURES));
    }

    gpu_preferences.gr_context_type = parse_default_gr_context_type(command_line, env);
    if matches!(
        gpu_preferences.gr_context_type,
        GrContextType::GraphiteDawn | GrContextType::GraphiteVulkan | GrContextType::Vulkan
    ) {
        // Set the default fallback type to GL so that the tests can fall back to GL
        // without GpuDataManagerImplPrivate.
        gpu_preferences.fallback_gr_context_types = VecDeque::from([GrContextType::Gl]);
    } else {
        gpu_preferences.fallback_gr_context_types.clear();
    }

    gpu_preferences.use_vulkan = if env.vulkan.using_vulkan {
        parse_vulkan_implementation_name(command_line, &env.vulkan)
    } else {
        VulkanImplementationName::None
    };

    // Vulkan Surface is not used on Fuchsia. Linux and ChromeOS read the switch.
    gpu_preferences.disable_vulkan_surface = has(gles2_switches::DISABLE_VULKAN_SURFACE);
    gpu_preferences.enable_gpu_blocked_time_metric = has(config_switches::ENABLE_GPU_BLOCKED_TIME);
    gpu_preferences
}

/// `base::SplitString(value, ",", KEEP_WHITESPACE, SPLIT_WANT_ALL)`. An empty
/// input gives no pieces.
fn split_keep_all(value: &str) -> Vec<String> {
    if value.is_empty() {
        return Vec::new();
    }
    value.split(',').map(str::to_owned).collect()
}

/// `ParseDefaultGrContextType`.
pub fn parse_default_gr_context_type(
    command_line: &CommandLine,
    env: &mut GpuEnv,
) -> GrContextType {
    if env.skia_use_dawn {
        if env
            .features
            .is_enabled(&features::LATE_GRAPHITE_FEATURE_CHECK)
        {
            // With the late check, only the disable flag gates Graphite. The full
            // feature and device check is deferred to the GPU process.
            if !command_line.has_switch(config_switches::DISABLE_SKIA_GRAPHITE) {
                if command_line.has_switch(config_switches::SKIA_GRAPHITE_VULKAN_BACKEND) {
                    return GrContextType::GraphiteVulkan;
                }
                return GrContextType::GraphiteDawn;
            }
        } else if features::is_skia_graphite_enabled(
            command_line,
            &env.features,
            &mut env.skia_graphite,
            env.platform,
        ) {
            if command_line.has_switch(config_switches::SKIA_GRAPHITE_VULKAN_BACKEND) {
                return GrContextType::GraphiteVulkan;
            }
            let value = command_line.switch_value(config_switches::SKIA_GRAPHITE_DAWN_BACKEND);
            if matches!(
                value,
                "" | config_switches::SKIA_GRAPHITE_DAWN_BACKEND_D3D11
                    | config_switches::SKIA_GRAPHITE_DAWN_BACKEND_D3D12
                    | config_switches::SKIA_GRAPHITE_DAWN_BACKEND_METAL
                    | config_switches::SKIA_GRAPHITE_DAWN_BACKEND_OPENGLES
                    | config_switches::SKIA_GRAPHITE_DAWN_BACKEND_SWIFTSHADER
                    | config_switches::SKIA_GRAPHITE_DAWN_BACKEND_VULKAN
            ) {
                return GrContextType::GraphiteDawn;
            }
            // Otherwise the C++ logs an error and falls back to Ganesh.
        }
    }
    if env.vulkan.using_vulkan {
        return GrContextType::Vulkan;
    }
    GrContextType::Gl
}

/// `MSAAIsSlow`.
pub fn msaa_is_slow(workarounds: &GpuDriverBugWorkarounds, features: &FeatureList) -> bool {
    // Only query the experiment flag if the host is affected by it, that is a
    // new Intel GPU. This avoids activating the experiment on other hosts.
    let affected_by_experiment = workarounds.msaa_is_slow && !workarounds.msaa_is_slow_2;
    if affected_by_experiment {
        !features.is_enabled(&features::ENABLE_MSAA_ON_NEW_INTEL_GPUS)
    } else {
        workarounds.msaa_is_slow
    }
}

/// `GetAggressiveMemoryLimitMultiplier`, for the Linux and ChromeOS branch.
fn get_aggressive_memory_limit_multiplier(memory_limit: MemoryLimit) -> f64 {
    // Desktop ignores pressure above the Moderate threshold (50%).
    if memory_limit >= MemoryLimit::moderate_pressure_threshold() {
        return 1.0;
    }
    // Interpolate the multiplier from 1.0 down to 0.25 between Moderate (50%) and
    // Critical (0%).
    let moderate = MemoryLimit::moderate_pressure_threshold().percent();
    let t = f64::from(moderate - memory_limit.percent()) / f64::from(moderate);
    // std::lerp(1.0, 0.25, t).
    (1.0 - t) + t * 0.25
}

/// `GetDefaultMemoryLimitMultiplier`: scale quadratically (for example, a 25%
/// cache size at a 50% memory limit).
fn get_default_memory_limit_multiplier(memory_limit: MemoryLimit) -> f64 {
    let ratio = memory_limit.ratio();
    ratio * ratio
}

/// `UpdateShaderCacheSizeOnMemoryPressure`.
pub fn update_shader_cache_size_on_memory_pressure(
    max_cache_size: usize,
    memory_pressure_level: MemoryPressureLevel,
    features: &FeatureList,
) -> usize {
    let memory_limit = match memory_pressure_level {
        MemoryPressureLevel::None => MemoryLimit::no_pressure_threshold(),
        MemoryPressureLevel::Moderate => MemoryLimit::moderate_pressure_threshold(),
        MemoryPressureLevel::Critical => MemoryLimit::critical_pressure_threshold(),
    };
    update_shader_cache_size_on_memory_limit(max_cache_size, memory_limit, features)
}

/// `UpdateShaderCacheSizeOnMemoryLimit`.
pub fn update_shader_cache_size_on_memory_limit(
    max_cache_size: usize,
    memory_limit: MemoryLimit,
    features: &FeatureList,
) -> usize {
    // Limits greater than 100% scale linearly.
    if memory_limit > MemoryLimit::no_pressure_threshold() {
        return memory_limit.scale(max_cache_size);
    }
    let multiplier = if features.is_enabled(&features::AGGRESSIVE_SHADER_CACHE_LIMITS) {
        get_aggressive_memory_limit_multiplier(memory_limit)
    } else {
        get_default_memory_limit_multiplier(memory_limit)
    };
    // The C++ converts the size to double and truncates the product.
    (max_cache_size as f64 * multiplier) as usize
}

#[cfg(test)]
mod tests;
