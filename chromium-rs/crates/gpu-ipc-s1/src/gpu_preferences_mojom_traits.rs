// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/gpu_preferences_mojom_traits.h`.
//!
//! The C++ header has the `EnumTraits` of the five `gpu.mojom` enums used by
//! `GpuPreferences`, and the `StructTraits` of `GpuPreferences`.
//!
//! The generated `gpu.mojom` types of these enums are not in `chromium-mojom`
//! yet. The `mojom` module here holds their values with the names of the mojom
//! file, so that the `EnumTraits` can be written. The conversions are total,
//! because the Rust enums have no invalid values: the C++ `NOTREACHED()` cases
//! cannot be reached.
//!
//! The generated `gpu.mojom.GpuPreferencesDataView` is not in any crate. The
//! `Read` of the C++ `StructTraits` calls its getters and `ReadXxx` functions,
//! so those calls are the trait [`GpuPreferencesDataView`], and the caller gives
//! the data view. A `read_*` call returns `None` where the C++ `ReadXxx`
//! returns false.
//!
//! The C++ `IS_OZONE` field `message_pump_type` is a `base::MessagePumpType`.
//! `gpu-config-s1` has no such field in `GpuPreferences`, so `gpu_preferences_read`
//! writes it to a separate out-parameter, and the getter
//! `message_pump_type` takes that value. `base::MessagePumpType` is ported
//! here, in [`MessagePumpType`], because no crate has it. The `IS_OZONE`
//! branch is always taken: the definition of `USE_OZONE` is not in the source
//! tree that this port was checked against.
//!
//! The getters of the C++ `StructTraits` are functions here, such as
//! `disable_accelerated_video_decode(prefs)`, which return the field of
//! `GpuPreferences`. A list is returned by reference, as in the C++ code.

use gpu_config_s1::gpu_preferences as gpu;
use std::collections::VecDeque;

/// The `gpu.mojom` enums of `gpu/ipc/common/gpu_preferences.mojom`, as the
/// generated Rust code would name them.
pub mod mojom {
    /// `gpu.mojom.GrContextType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum GrContextType {
        None,
        Gl,
        Vulkan,
        GraphiteDawn,
        GraphiteVulkan,
    }

    /// `gpu.mojom.VulkanImplementationName`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum VulkanImplementationName {
        None,
        Native,
        ForcedNative,
        Swiftshader,
    }

    /// `gpu.mojom.WebGPUAdapterName`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum WebGPUAdapterName {
        Default,
        D3D11,
        OpenGLES,
        SwiftShader,
    }

    /// `gpu.mojom.WebGPUPowerPreference`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum WebGPUPowerPreference {
        None,
        DefaultLowPower,
        DefaultHighPerformance,
        ForceLowPower,
        ForceHighPerformance,
    }

    /// `gpu.mojom.DawnBackendValidationLevel`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum DawnBackendValidationLevel {
        Disabled,
        Partial,
        Full,
    }

    /// `mojo_base.mojom.MessagePumpType`, as used by `GpuPreferences` on Linux
    /// and ChromeOS (`kJava` is Android only and `kNsRunloop` is Apple only).
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum MessagePumpType {
        Default,
        Ui,
        Custom,
        Io,
    }
}

/// `base::MessagePumpType` of `base/message_loop/message_pump_type.h`, for the
/// Linux and ChromeOS builds (`JAVA` is Android only and `NS_RUNLOOP` is Apple
/// only). No crate has it yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MessagePumpType {
    /// `base::MessagePumpType::DEFAULT`.
    Default,
    /// `base::MessagePumpType::UI`.
    Ui,
    /// `base::MessagePumpType::CUSTOM`.
    Custom,
    /// `base::MessagePumpType::IO`.
    Io,
}

/// `EnumTraits<mojo_base::mojom::MessagePumpType, base::MessagePumpType>::ToMojom`
/// of `mojo/public/cpp/base/message_pump_type_mojom_traits.cc`, which is not in
/// this slice.
pub fn message_pump_type_to_mojom(input: MessagePumpType) -> mojom::MessagePumpType {
    match input {
        MessagePumpType::Default => mojom::MessagePumpType::Default,
        MessagePumpType::Ui => mojom::MessagePumpType::Ui,
        MessagePumpType::Custom => mojom::MessagePumpType::Custom,
        MessagePumpType::Io => mojom::MessagePumpType::Io,
    }
}

/// `EnumTraits<mojo_base::mojom::MessagePumpType, base::MessagePumpType>::FromMojom`
/// of `mojo/public/cpp/base/message_pump_type_mojom_traits.cc`, which is not in
/// this slice.
pub fn message_pump_type_from_mojom(input: mojom::MessagePumpType) -> MessagePumpType {
    match input {
        mojom::MessagePumpType::Default => MessagePumpType::Default,
        mojom::MessagePumpType::Ui => MessagePumpType::Ui,
        mojom::MessagePumpType::Custom => MessagePumpType::Custom,
        mojom::MessagePumpType::Io => MessagePumpType::Io,
    }
}

/// `EnumTraits<gpu::mojom::GrContextType, gpu::GrContextType>::ToMojom`.
pub fn gr_context_type_to_mojom(input: gpu::GrContextType) -> mojom::GrContextType {
    match input {
        gpu::GrContextType::None => mojom::GrContextType::None,
        gpu::GrContextType::Gl => mojom::GrContextType::Gl,
        gpu::GrContextType::Vulkan => mojom::GrContextType::Vulkan,
        gpu::GrContextType::GraphiteDawn => mojom::GrContextType::GraphiteDawn,
        gpu::GrContextType::GraphiteVulkan => mojom::GrContextType::GraphiteVulkan,
    }
}

/// `EnumTraits<gpu::mojom::GrContextType, gpu::GrContextType>::FromMojom`.
pub fn gr_context_type_from_mojom(input: mojom::GrContextType) -> gpu::GrContextType {
    match input {
        mojom::GrContextType::None => gpu::GrContextType::None,
        mojom::GrContextType::Gl => gpu::GrContextType::Gl,
        mojom::GrContextType::Vulkan => gpu::GrContextType::Vulkan,
        mojom::GrContextType::GraphiteDawn => gpu::GrContextType::GraphiteDawn,
        mojom::GrContextType::GraphiteVulkan => gpu::GrContextType::GraphiteVulkan,
    }
}

/// `EnumTraits<gpu::mojom::VulkanImplementationName, gpu::VulkanImplementationName>::ToMojom`.
pub fn vulkan_implementation_name_to_mojom(
    input: gpu::VulkanImplementationName,
) -> mojom::VulkanImplementationName {
    match input {
        gpu::VulkanImplementationName::None => mojom::VulkanImplementationName::None,
        gpu::VulkanImplementationName::Native => mojom::VulkanImplementationName::Native,
        gpu::VulkanImplementationName::ForcedNative => {
            mojom::VulkanImplementationName::ForcedNative
        }
        gpu::VulkanImplementationName::Swiftshader => mojom::VulkanImplementationName::Swiftshader,
    }
}

/// `EnumTraits<gpu::mojom::VulkanImplementationName, gpu::VulkanImplementationName>::FromMojom`.
pub fn vulkan_implementation_name_from_mojom(
    input: mojom::VulkanImplementationName,
) -> gpu::VulkanImplementationName {
    match input {
        mojom::VulkanImplementationName::None => gpu::VulkanImplementationName::None,
        mojom::VulkanImplementationName::Native => gpu::VulkanImplementationName::Native,
        mojom::VulkanImplementationName::ForcedNative => {
            gpu::VulkanImplementationName::ForcedNative
        }
        mojom::VulkanImplementationName::Swiftshader => gpu::VulkanImplementationName::Swiftshader,
    }
}

/// `EnumTraits<gpu::mojom::WebGPUAdapterName, gpu::WebGPUAdapterName>::ToMojom`.
pub fn webgpu_adapter_name_to_mojom(input: gpu::WebGPUAdapterName) -> mojom::WebGPUAdapterName {
    match input {
        gpu::WebGPUAdapterName::Default => mojom::WebGPUAdapterName::Default,
        gpu::WebGPUAdapterName::D3D11 => mojom::WebGPUAdapterName::D3D11,
        gpu::WebGPUAdapterName::OpenGLES => mojom::WebGPUAdapterName::OpenGLES,
        gpu::WebGPUAdapterName::SwiftShader => mojom::WebGPUAdapterName::SwiftShader,
    }
}

/// `EnumTraits<gpu::mojom::WebGPUAdapterName, gpu::WebGPUAdapterName>::FromMojom`.
pub fn webgpu_adapter_name_from_mojom(input: mojom::WebGPUAdapterName) -> gpu::WebGPUAdapterName {
    match input {
        mojom::WebGPUAdapterName::Default => gpu::WebGPUAdapterName::Default,
        mojom::WebGPUAdapterName::D3D11 => gpu::WebGPUAdapterName::D3D11,
        mojom::WebGPUAdapterName::OpenGLES => gpu::WebGPUAdapterName::OpenGLES,
        mojom::WebGPUAdapterName::SwiftShader => gpu::WebGPUAdapterName::SwiftShader,
    }
}

/// `EnumTraits<gpu::mojom::WebGPUPowerPreference, gpu::WebGPUPowerPreference>::ToMojom`.
pub fn webgpu_power_preference_to_mojom(
    input: gpu::WebGPUPowerPreference,
) -> mojom::WebGPUPowerPreference {
    match input {
        gpu::WebGPUPowerPreference::None => mojom::WebGPUPowerPreference::None,
        gpu::WebGPUPowerPreference::DefaultLowPower => {
            mojom::WebGPUPowerPreference::DefaultLowPower
        }
        gpu::WebGPUPowerPreference::DefaultHighPerformance => {
            mojom::WebGPUPowerPreference::DefaultHighPerformance
        }
        gpu::WebGPUPowerPreference::ForceLowPower => mojom::WebGPUPowerPreference::ForceLowPower,
        gpu::WebGPUPowerPreference::ForceHighPerformance => {
            mojom::WebGPUPowerPreference::ForceHighPerformance
        }
    }
}

/// `EnumTraits<gpu::mojom::WebGPUPowerPreference, gpu::WebGPUPowerPreference>::FromMojom`.
pub fn webgpu_power_preference_from_mojom(
    input: mojom::WebGPUPowerPreference,
) -> gpu::WebGPUPowerPreference {
    match input {
        mojom::WebGPUPowerPreference::None => gpu::WebGPUPowerPreference::None,
        mojom::WebGPUPowerPreference::DefaultLowPower => {
            gpu::WebGPUPowerPreference::DefaultLowPower
        }
        mojom::WebGPUPowerPreference::DefaultHighPerformance => {
            gpu::WebGPUPowerPreference::DefaultHighPerformance
        }
        mojom::WebGPUPowerPreference::ForceLowPower => gpu::WebGPUPowerPreference::ForceLowPower,
        mojom::WebGPUPowerPreference::ForceHighPerformance => {
            gpu::WebGPUPowerPreference::ForceHighPerformance
        }
    }
}

/// `EnumTraits<gpu::mojom::DawnBackendValidationLevel, gpu::DawnBackendValidationLevel>::ToMojom`.
pub fn dawn_backend_validation_level_to_mojom(
    input: gpu::DawnBackendValidationLevel,
) -> mojom::DawnBackendValidationLevel {
    match input {
        gpu::DawnBackendValidationLevel::Disabled => mojom::DawnBackendValidationLevel::Disabled,
        gpu::DawnBackendValidationLevel::Partial => mojom::DawnBackendValidationLevel::Partial,
        gpu::DawnBackendValidationLevel::Full => mojom::DawnBackendValidationLevel::Full,
    }
}

/// `EnumTraits<gpu::mojom::DawnBackendValidationLevel, gpu::DawnBackendValidationLevel>::FromMojom`.
pub fn dawn_backend_validation_level_from_mojom(
    input: mojom::DawnBackendValidationLevel,
) -> gpu::DawnBackendValidationLevel {
    match input {
        mojom::DawnBackendValidationLevel::Disabled => gpu::DawnBackendValidationLevel::Disabled,
        mojom::DawnBackendValidationLevel::Partial => gpu::DawnBackendValidationLevel::Partial,
        mojom::DawnBackendValidationLevel::Full => gpu::DawnBackendValidationLevel::Full,
    }
}

/// The calls that `StructTraits<gpu::mojom::GpuPreferencesDataView,
/// gpu::GpuPreferences>::Read` makes on the data view, in the order of the C++
/// code. The generated data view is not in any crate.
///
/// A method without `read_` returns the value that the C++ getter returns. A
/// `read_` method returns `None` where the C++ `ReadXxx` returns false: the
/// mojom value could not be read. The `read_` methods of the enums return the
/// mojom enum, which [`gpu_preferences_read`] converts with the `FromMojom`
/// function of the enum.
pub trait GpuPreferencesDataView {
    fn disable_accelerated_video_decode(&self) -> bool;
    fn disable_accelerated_video_encode(&self) -> bool;
    fn gpu_startup_dialog(&self) -> bool;
    fn disable_gpu_watchdog(&self) -> bool;
    fn gpu_sandbox_start_early(&self) -> bool;
    fn enable_low_latency_dxva(&self) -> bool;
    fn enable_nv12_dxgi_video(&self) -> bool;
    fn disable_software_rasterizer(&self) -> bool;
    fn log_gpu_control_list_decisions(&self) -> bool;
    fn compile_shader_always_succeeds(&self) -> bool;
    fn disable_gl_error_limit(&self) -> bool;
    fn disable_glsl_translator(&self) -> bool;
    fn disable_shader_name_hashing(&self) -> bool;
    fn enable_gpu_command_logging(&self) -> bool;
    fn enable_gpu_debugging(&self) -> bool;
    fn enable_gpu_service_logging_gpu(&self) -> bool;
    fn enable_gpu_driver_debug_logging(&self) -> bool;
    fn enforce_gl_minimums(&self) -> bool;
    fn force_gpu_mem_discardable_limit_bytes(&self) -> u32;
    fn force_max_texture_size(&self) -> u32;
    fn gpu_program_cache_size(&self) -> u32;
    fn disable_gpu_shader_disk_cache(&self) -> bool;
    fn enable_threaded_texture_mailboxes(&self) -> bool;
    fn gl_shader_interm_output(&self) -> bool;
    fn perform_graphite_precompilation(&self) -> bool;
    fn enable_gpu_service_logging(&self) -> bool;
    fn enable_gpu_service_tracing(&self) -> bool;
    fn use_passthrough_cmd_decoder(&self) -> bool;
    fn ignore_gpu_blocklist(&self) -> bool;
    /// `ReadIgnoredGpuBlocklistEntries`.
    fn read_ignored_gpu_blocklist_entries(&self) -> Option<Vec<u32>>;
    fn watchdog_starts_backgrounded(&self) -> bool;
    /// `ReadGrContextType`.
    fn read_gr_context_type(&self) -> Option<mojom::GrContextType>;
    /// `ReadFallbackGrContextTypes`.
    fn read_fallback_gr_context_types(&self) -> Option<Vec<mojom::GrContextType>>;
    /// `ReadUseVulkan`.
    fn read_use_vulkan(&self) -> Option<mojom::VulkanImplementationName>;
    fn enable_vulkan_protected_memory(&self) -> bool;
    fn disable_vulkan_surface(&self) -> bool;
    fn disable_vulkan_fallback_to_gl_for_testing(&self) -> bool;
    fn vulkan_heap_memory_limit(&self) -> u32;
    fn vulkan_sync_cpu_memory_limit(&self) -> u32;
    fn enable_gpu_benchmarking_extension(&self) -> bool;
    fn enable_webgpu(&self) -> bool;
    fn enable_unsafe_webgpu(&self) -> bool;
    fn enable_webgpu_developer_features(&self) -> bool;
    fn enable_webgpu_experimental_features(&self) -> bool;
    /// `ReadUseWebgpuAdapter`.
    fn read_use_webgpu_adapter(&self) -> Option<mojom::WebGPUAdapterName>;
    /// `ReadUseWebgpuPowerPreference`.
    fn read_use_webgpu_power_preference(&self) -> Option<mojom::WebGPUPowerPreference>;
    fn force_webgpu_compat(&self) -> bool;
    /// `ReadEnableDawnBackendValidation`.
    fn read_enable_dawn_backend_validation(&self) -> Option<mojom::DawnBackendValidationLevel>;
    /// `ReadEnabledDawnFeaturesList`.
    fn read_enabled_dawn_features_list(&self) -> Option<Vec<String>>;
    /// `ReadDisabledDawnFeaturesList`.
    fn read_disabled_dawn_features_list(&self) -> Option<Vec<String>>;
    fn enable_perf_data_collection(&self) -> bool;
    /// `ReadMessagePumpType`, the `IS_OZONE` field, which is read on the Linux
    /// and ChromeOS builds.
    fn read_message_pump_type(&self) -> Option<mojom::MessagePumpType>;
    fn enable_native_gpu_memory_buffers(&self) -> bool;
    fn force_separate_egl_display_for_webgl_testing(&self) -> bool;
}

/// `StructTraits<gpu::mojom::GpuPreferencesDataView, gpu::GpuPreferences>::Read`.
///
/// The fields are written in the order of the C++ code, and the first failing
/// read returns false. The fields before it keep their new values, as in the C++
/// code. `out_message_pump_type` is the `IS_OZONE` field, which `GpuPreferences`
/// does not have here.
pub fn gpu_preferences_read<D: GpuPreferencesDataView + ?Sized>(
    data: &D,
    out: &mut gpu::GpuPreferences,
    out_message_pump_type: &mut MessagePumpType,
) -> bool {
    out.disable_accelerated_video_decode = data.disable_accelerated_video_decode();
    out.disable_accelerated_video_encode = data.disable_accelerated_video_encode();
    out.gpu_startup_dialog = data.gpu_startup_dialog();
    out.disable_gpu_watchdog = data.disable_gpu_watchdog();
    out.gpu_sandbox_start_early = data.gpu_sandbox_start_early();
    out.enable_low_latency_dxva = data.enable_low_latency_dxva();
    out.enable_nv12_dxgi_video = data.enable_nv12_dxgi_video();
    out.disable_software_rasterizer = data.disable_software_rasterizer();
    out.log_gpu_control_list_decisions = data.log_gpu_control_list_decisions();
    out.compile_shader_always_succeeds = data.compile_shader_always_succeeds();
    out.disable_gl_error_limit = data.disable_gl_error_limit();
    out.disable_glsl_translator = data.disable_glsl_translator();
    out.disable_shader_name_hashing = data.disable_shader_name_hashing();
    out.enable_gpu_command_logging = data.enable_gpu_command_logging();
    out.enable_gpu_debugging = data.enable_gpu_debugging();
    out.enable_gpu_service_logging_gpu = data.enable_gpu_service_logging_gpu();
    out.enable_gpu_driver_debug_logging = data.enable_gpu_driver_debug_logging();
    out.enforce_gl_minimums = data.enforce_gl_minimums();
    out.force_gpu_mem_discardable_limit_bytes = data.force_gpu_mem_discardable_limit_bytes();
    out.force_max_texture_size = data.force_max_texture_size();
    // The C++ field is `uint32_t`; the Rust field is `usize`, which holds it.
    out.gpu_program_cache_size = data.gpu_program_cache_size() as usize;
    out.disable_gpu_shader_disk_cache = data.disable_gpu_shader_disk_cache();
    out.enable_threaded_texture_mailboxes = data.enable_threaded_texture_mailboxes();
    out.gl_shader_interm_output = data.gl_shader_interm_output();
    out.perform_graphite_precompilation = data.perform_graphite_precompilation();
    out.enable_gpu_service_logging = data.enable_gpu_service_logging();
    out.enable_gpu_service_tracing = data.enable_gpu_service_tracing();
    out.use_passthrough_cmd_decoder = data.use_passthrough_cmd_decoder();

    out.ignore_gpu_blocklist = data.ignore_gpu_blocklist();
    let Some(entries) = data.read_ignored_gpu_blocklist_entries() else {
        return false;
    };
    out.ignored_gpu_blocklist_entries = entries;
    out.watchdog_starts_backgrounded = data.watchdog_starts_backgrounded();
    let Some(gr_context_type) = data.read_gr_context_type() else {
        return false;
    };
    out.gr_context_type = gr_context_type_from_mojom(gr_context_type);
    let Some(fallback) = data.read_fallback_gr_context_types() else {
        return false;
    };
    out.fallback_gr_context_types = fallback
        .into_iter()
        .map(gr_context_type_from_mojom)
        .collect::<VecDeque<_>>();
    let Some(use_vulkan) = data.read_use_vulkan() else {
        return false;
    };
    out.use_vulkan = vulkan_implementation_name_from_mojom(use_vulkan);
    out.enable_vulkan_protected_memory = data.enable_vulkan_protected_memory();
    out.disable_vulkan_surface = data.disable_vulkan_surface();
    out.disable_vulkan_fallback_to_gl_for_testing =
        data.disable_vulkan_fallback_to_gl_for_testing();
    out.vulkan_heap_memory_limit = data.vulkan_heap_memory_limit();
    out.vulkan_sync_cpu_memory_limit = data.vulkan_sync_cpu_memory_limit();
    out.enable_gpu_benchmarking_extension = data.enable_gpu_benchmarking_extension();
    out.enable_webgpu = data.enable_webgpu();
    out.enable_unsafe_webgpu = data.enable_unsafe_webgpu();
    out.enable_webgpu_developer_features = data.enable_webgpu_developer_features();
    out.enable_webgpu_experimental_features = data.enable_webgpu_experimental_features();
    let Some(adapter) = data.read_use_webgpu_adapter() else {
        return false;
    };
    out.use_webgpu_adapter = webgpu_adapter_name_from_mojom(adapter);
    let Some(power) = data.read_use_webgpu_power_preference() else {
        return false;
    };
    out.use_webgpu_power_preference = webgpu_power_preference_from_mojom(power);
    out.force_webgpu_compat = data.force_webgpu_compat();
    let Some(validation) = data.read_enable_dawn_backend_validation() else {
        return false;
    };
    out.enable_dawn_backend_validation = dawn_backend_validation_level_from_mojom(validation);
    let Some(enabled) = data.read_enabled_dawn_features_list() else {
        return false;
    };
    out.enabled_dawn_features_list = enabled;
    let Some(disabled) = data.read_disabled_dawn_features_list() else {
        return false;
    };
    out.disabled_dawn_features_list = disabled;

    out.enable_perf_data_collection = data.enable_perf_data_collection();

    // `IS_OZONE`: this build has the field.
    let Some(pump) = data.read_message_pump_type() else {
        return false;
    };
    *out_message_pump_type = message_pump_type_from_mojom(pump);

    out.enable_native_gpu_memory_buffers = data.enable_native_gpu_memory_buffers();

    out.force_separate_egl_display_for_webgl_testing =
        data.force_separate_egl_display_for_webgl_testing();

    true
}

/// The getters of `StructTraits<GpuPreferencesDataView, GpuPreferences>`. Each returns the
/// field, and a list is returned by reference, as in the C++ code.
pub fn disable_accelerated_video_decode(prefs: &gpu::GpuPreferences) -> bool {
    prefs.disable_accelerated_video_decode
}

pub fn disable_accelerated_video_encode(prefs: &gpu::GpuPreferences) -> bool {
    prefs.disable_accelerated_video_encode
}

pub fn gpu_startup_dialog(prefs: &gpu::GpuPreferences) -> bool {
    prefs.gpu_startup_dialog
}

pub fn disable_gpu_watchdog(prefs: &gpu::GpuPreferences) -> bool {
    prefs.disable_gpu_watchdog
}

pub fn gpu_sandbox_start_early(prefs: &gpu::GpuPreferences) -> bool {
    prefs.gpu_sandbox_start_early
}

pub fn enable_low_latency_dxva(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_low_latency_dxva
}

pub fn enable_nv12_dxgi_video(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_nv12_dxgi_video
}

pub fn disable_software_rasterizer(prefs: &gpu::GpuPreferences) -> bool {
    prefs.disable_software_rasterizer
}

pub fn log_gpu_control_list_decisions(prefs: &gpu::GpuPreferences) -> bool {
    prefs.log_gpu_control_list_decisions
}

pub fn compile_shader_always_succeeds(prefs: &gpu::GpuPreferences) -> bool {
    prefs.compile_shader_always_succeeds
}

pub fn disable_gl_error_limit(prefs: &gpu::GpuPreferences) -> bool {
    prefs.disable_gl_error_limit
}

pub fn disable_glsl_translator(prefs: &gpu::GpuPreferences) -> bool {
    prefs.disable_glsl_translator
}

pub fn disable_shader_name_hashing(prefs: &gpu::GpuPreferences) -> bool {
    prefs.disable_shader_name_hashing
}

pub fn enable_gpu_command_logging(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_gpu_command_logging
}

pub fn enable_gpu_debugging(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_gpu_debugging
}

pub fn enable_gpu_service_logging_gpu(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_gpu_service_logging_gpu
}

pub fn enable_gpu_driver_debug_logging(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_gpu_driver_debug_logging
}

pub fn enforce_gl_minimums(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enforce_gl_minimums
}

pub fn force_gpu_mem_discardable_limit_bytes(prefs: &gpu::GpuPreferences) -> u32 {
    prefs.force_gpu_mem_discardable_limit_bytes
}

pub fn force_max_texture_size(prefs: &gpu::GpuPreferences) -> u32 {
    prefs.force_max_texture_size
}

pub fn gpu_program_cache_size(prefs: &gpu::GpuPreferences) -> usize {
    prefs.gpu_program_cache_size
}

pub fn disable_gpu_shader_disk_cache(prefs: &gpu::GpuPreferences) -> bool {
    prefs.disable_gpu_shader_disk_cache
}

pub fn enable_threaded_texture_mailboxes(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_threaded_texture_mailboxes
}

pub fn gl_shader_interm_output(prefs: &gpu::GpuPreferences) -> bool {
    prefs.gl_shader_interm_output
}

pub fn perform_graphite_precompilation(prefs: &gpu::GpuPreferences) -> bool {
    prefs.perform_graphite_precompilation
}

pub fn enable_gpu_service_logging(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_gpu_service_logging
}

pub fn enable_gpu_service_tracing(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_gpu_service_tracing
}

pub fn use_passthrough_cmd_decoder(prefs: &gpu::GpuPreferences) -> bool {
    prefs.use_passthrough_cmd_decoder
}

pub fn ignore_gpu_blocklist(prefs: &gpu::GpuPreferences) -> bool {
    prefs.ignore_gpu_blocklist
}

pub fn ignored_gpu_blocklist_entries(prefs: &gpu::GpuPreferences) -> &Vec<u32> {
    &prefs.ignored_gpu_blocklist_entries
}

pub fn watchdog_starts_backgrounded(prefs: &gpu::GpuPreferences) -> bool {
    prefs.watchdog_starts_backgrounded
}

pub fn gr_context_type(prefs: &gpu::GpuPreferences) -> gpu::GrContextType {
    prefs.gr_context_type
}

pub fn fallback_gr_context_types(prefs: &gpu::GpuPreferences) -> &VecDeque<gpu::GrContextType> {
    &prefs.fallback_gr_context_types
}

pub fn use_vulkan(prefs: &gpu::GpuPreferences) -> gpu::VulkanImplementationName {
    prefs.use_vulkan
}

pub fn enable_vulkan_protected_memory(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_vulkan_protected_memory
}

pub fn disable_vulkan_surface(prefs: &gpu::GpuPreferences) -> bool {
    prefs.disable_vulkan_surface
}

pub fn disable_vulkan_fallback_to_gl_for_testing(prefs: &gpu::GpuPreferences) -> bool {
    prefs.disable_vulkan_fallback_to_gl_for_testing
}

pub fn vulkan_heap_memory_limit(prefs: &gpu::GpuPreferences) -> u32 {
    prefs.vulkan_heap_memory_limit
}

pub fn vulkan_sync_cpu_memory_limit(prefs: &gpu::GpuPreferences) -> u32 {
    prefs.vulkan_sync_cpu_memory_limit
}

pub fn enable_gpu_benchmarking_extension(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_gpu_benchmarking_extension
}

pub fn enable_webgpu(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_webgpu
}

pub fn enable_unsafe_webgpu(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_unsafe_webgpu
}

pub fn enable_webgpu_developer_features(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_webgpu_developer_features
}

pub fn enable_webgpu_experimental_features(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_webgpu_experimental_features
}

pub fn use_webgpu_adapter(prefs: &gpu::GpuPreferences) -> gpu::WebGPUAdapterName {
    prefs.use_webgpu_adapter
}

pub fn use_webgpu_power_preference(prefs: &gpu::GpuPreferences) -> gpu::WebGPUPowerPreference {
    prefs.use_webgpu_power_preference
}

pub fn force_webgpu_compat(prefs: &gpu::GpuPreferences) -> bool {
    prefs.force_webgpu_compat
}

pub fn enable_dawn_backend_validation(
    prefs: &gpu::GpuPreferences,
) -> gpu::DawnBackendValidationLevel {
    prefs.enable_dawn_backend_validation
}

pub fn enabled_dawn_features_list(prefs: &gpu::GpuPreferences) -> &Vec<String> {
    &prefs.enabled_dawn_features_list
}

pub fn disabled_dawn_features_list(prefs: &gpu::GpuPreferences) -> &Vec<String> {
    &prefs.disabled_dawn_features_list
}

pub fn enable_perf_data_collection(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_perf_data_collection
}

/// The getter `message_pump_type` of the `IS_OZONE` branch. The C++ getter returns
/// `prefs.message_pump_type`; `GpuPreferences` has no such field here, so the value
/// is the one that [`gpu_preferences_read`] wrote beside the preferences.
pub fn message_pump_type(message_pump_type: &MessagePumpType) -> MessagePumpType {
    *message_pump_type
}

pub fn enable_native_gpu_memory_buffers(prefs: &gpu::GpuPreferences) -> bool {
    prefs.enable_native_gpu_memory_buffers
}

pub fn force_separate_egl_display_for_webgl_testing(prefs: &gpu::GpuPreferences) -> bool {
    prefs.force_separate_egl_display_for_webgl_testing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gr_context_type_round_trips() {
        for value in [
            gpu::GrContextType::None,
            gpu::GrContextType::Gl,
            gpu::GrContextType::Vulkan,
            gpu::GrContextType::GraphiteDawn,
            gpu::GrContextType::GraphiteVulkan,
        ] {
            assert_eq!(
                gr_context_type_from_mojom(gr_context_type_to_mojom(value)),
                value
            );
        }
        assert_eq!(
            gr_context_type_to_mojom(gpu::GrContextType::Gl),
            mojom::GrContextType::Gl
        );
    }

    #[test]
    fn vulkan_and_webgpu_enums_round_trip() {
        for value in [
            gpu::VulkanImplementationName::None,
            gpu::VulkanImplementationName::Native,
            gpu::VulkanImplementationName::ForcedNative,
            gpu::VulkanImplementationName::Swiftshader,
        ] {
            assert_eq!(
                vulkan_implementation_name_from_mojom(vulkan_implementation_name_to_mojom(value)),
                value
            );
        }
        for value in [
            gpu::WebGPUAdapterName::Default,
            gpu::WebGPUAdapterName::D3D11,
            gpu::WebGPUAdapterName::OpenGLES,
            gpu::WebGPUAdapterName::SwiftShader,
        ] {
            assert_eq!(
                webgpu_adapter_name_from_mojom(webgpu_adapter_name_to_mojom(value)),
                value
            );
        }
        for value in [
            gpu::WebGPUPowerPreference::None,
            gpu::WebGPUPowerPreference::DefaultLowPower,
            gpu::WebGPUPowerPreference::DefaultHighPerformance,
            gpu::WebGPUPowerPreference::ForceLowPower,
            gpu::WebGPUPowerPreference::ForceHighPerformance,
        ] {
            assert_eq!(
                webgpu_power_preference_from_mojom(webgpu_power_preference_to_mojom(value)),
                value
            );
        }
    }

    /// A data view that answers the reads from `prefs`, and the `IS_OZONE` read from
    /// `message_pump_type`. `fail` names the one read that returns `None`. The fake
    /// stands in for the serializer, which no crate has, so its answers are the
    /// values that the serializer would have decoded.
    struct FakeDataView {
        prefs: gpu::GpuPreferences,
        message_pump_type: MessagePumpType,
        fail: Option<&'static str>,
    }

    impl FakeDataView {
        fn new(prefs: gpu::GpuPreferences) -> Self {
            FakeDataView {
                prefs,
                message_pump_type: MessagePumpType::Default,
                fail: None,
            }
        }

        fn read<T>(&self, name: &str, value: T) -> Option<T> {
            if self.fail == Some(name) {
                None
            } else {
                Some(value)
            }
        }
    }

    impl GpuPreferencesDataView for FakeDataView {
        fn disable_accelerated_video_decode(&self) -> bool {
            self.prefs.disable_accelerated_video_decode
        }
        fn disable_accelerated_video_encode(&self) -> bool {
            self.prefs.disable_accelerated_video_encode
        }
        fn gpu_startup_dialog(&self) -> bool {
            self.prefs.gpu_startup_dialog
        }
        fn disable_gpu_watchdog(&self) -> bool {
            self.prefs.disable_gpu_watchdog
        }
        fn gpu_sandbox_start_early(&self) -> bool {
            self.prefs.gpu_sandbox_start_early
        }
        fn enable_low_latency_dxva(&self) -> bool {
            self.prefs.enable_low_latency_dxva
        }
        fn enable_nv12_dxgi_video(&self) -> bool {
            self.prefs.enable_nv12_dxgi_video
        }
        fn disable_software_rasterizer(&self) -> bool {
            self.prefs.disable_software_rasterizer
        }
        fn log_gpu_control_list_decisions(&self) -> bool {
            self.prefs.log_gpu_control_list_decisions
        }
        fn compile_shader_always_succeeds(&self) -> bool {
            self.prefs.compile_shader_always_succeeds
        }
        fn disable_gl_error_limit(&self) -> bool {
            self.prefs.disable_gl_error_limit
        }
        fn disable_glsl_translator(&self) -> bool {
            self.prefs.disable_glsl_translator
        }
        fn disable_shader_name_hashing(&self) -> bool {
            self.prefs.disable_shader_name_hashing
        }
        fn enable_gpu_command_logging(&self) -> bool {
            self.prefs.enable_gpu_command_logging
        }
        fn enable_gpu_debugging(&self) -> bool {
            self.prefs.enable_gpu_debugging
        }
        fn enable_gpu_service_logging_gpu(&self) -> bool {
            self.prefs.enable_gpu_service_logging_gpu
        }
        fn enable_gpu_driver_debug_logging(&self) -> bool {
            self.prefs.enable_gpu_driver_debug_logging
        }
        fn enforce_gl_minimums(&self) -> bool {
            self.prefs.enforce_gl_minimums
        }
        fn force_gpu_mem_discardable_limit_bytes(&self) -> u32 {
            self.prefs.force_gpu_mem_discardable_limit_bytes
        }
        fn force_max_texture_size(&self) -> u32 {
            self.prefs.force_max_texture_size
        }
        fn gpu_program_cache_size(&self) -> u32 {
            u32::try_from(self.prefs.gpu_program_cache_size).expect("test value fits")
        }
        fn disable_gpu_shader_disk_cache(&self) -> bool {
            self.prefs.disable_gpu_shader_disk_cache
        }
        fn enable_threaded_texture_mailboxes(&self) -> bool {
            self.prefs.enable_threaded_texture_mailboxes
        }
        fn gl_shader_interm_output(&self) -> bool {
            self.prefs.gl_shader_interm_output
        }
        fn perform_graphite_precompilation(&self) -> bool {
            self.prefs.perform_graphite_precompilation
        }
        fn enable_gpu_service_logging(&self) -> bool {
            self.prefs.enable_gpu_service_logging
        }
        fn enable_gpu_service_tracing(&self) -> bool {
            self.prefs.enable_gpu_service_tracing
        }
        fn use_passthrough_cmd_decoder(&self) -> bool {
            self.prefs.use_passthrough_cmd_decoder
        }
        fn ignore_gpu_blocklist(&self) -> bool {
            self.prefs.ignore_gpu_blocklist
        }
        fn read_ignored_gpu_blocklist_entries(&self) -> Option<Vec<u32>> {
            self.read(
                "ignored_gpu_blocklist_entries",
                self.prefs.ignored_gpu_blocklist_entries.clone(),
            )
        }
        fn watchdog_starts_backgrounded(&self) -> bool {
            self.prefs.watchdog_starts_backgrounded
        }
        fn read_gr_context_type(&self) -> Option<mojom::GrContextType> {
            self.read(
                "gr_context_type",
                gr_context_type_to_mojom(self.prefs.gr_context_type),
            )
        }
        fn read_fallback_gr_context_types(&self) -> Option<Vec<mojom::GrContextType>> {
            self.read(
                "fallback_gr_context_types",
                self.prefs
                    .fallback_gr_context_types
                    .iter()
                    .map(|&t| gr_context_type_to_mojom(t))
                    .collect(),
            )
        }
        fn read_use_vulkan(&self) -> Option<mojom::VulkanImplementationName> {
            self.read(
                "use_vulkan",
                vulkan_implementation_name_to_mojom(self.prefs.use_vulkan),
            )
        }
        fn enable_vulkan_protected_memory(&self) -> bool {
            self.prefs.enable_vulkan_protected_memory
        }
        fn disable_vulkan_surface(&self) -> bool {
            self.prefs.disable_vulkan_surface
        }
        fn disable_vulkan_fallback_to_gl_for_testing(&self) -> bool {
            self.prefs.disable_vulkan_fallback_to_gl_for_testing
        }
        fn vulkan_heap_memory_limit(&self) -> u32 {
            self.prefs.vulkan_heap_memory_limit
        }
        fn vulkan_sync_cpu_memory_limit(&self) -> u32 {
            self.prefs.vulkan_sync_cpu_memory_limit
        }
        fn enable_gpu_benchmarking_extension(&self) -> bool {
            self.prefs.enable_gpu_benchmarking_extension
        }
        fn enable_webgpu(&self) -> bool {
            self.prefs.enable_webgpu
        }
        fn enable_unsafe_webgpu(&self) -> bool {
            self.prefs.enable_unsafe_webgpu
        }
        fn enable_webgpu_developer_features(&self) -> bool {
            self.prefs.enable_webgpu_developer_features
        }
        fn enable_webgpu_experimental_features(&self) -> bool {
            self.prefs.enable_webgpu_experimental_features
        }
        fn read_use_webgpu_adapter(&self) -> Option<mojom::WebGPUAdapterName> {
            self.read(
                "use_webgpu_adapter",
                webgpu_adapter_name_to_mojom(self.prefs.use_webgpu_adapter),
            )
        }
        fn read_use_webgpu_power_preference(&self) -> Option<mojom::WebGPUPowerPreference> {
            self.read(
                "use_webgpu_power_preference",
                webgpu_power_preference_to_mojom(self.prefs.use_webgpu_power_preference),
            )
        }
        fn force_webgpu_compat(&self) -> bool {
            self.prefs.force_webgpu_compat
        }
        fn read_enable_dawn_backend_validation(&self) -> Option<mojom::DawnBackendValidationLevel> {
            self.read(
                "enable_dawn_backend_validation",
                dawn_backend_validation_level_to_mojom(self.prefs.enable_dawn_backend_validation),
            )
        }
        fn read_enabled_dawn_features_list(&self) -> Option<Vec<String>> {
            self.read(
                "enabled_dawn_features_list",
                self.prefs.enabled_dawn_features_list.clone(),
            )
        }
        fn read_disabled_dawn_features_list(&self) -> Option<Vec<String>> {
            self.read(
                "disabled_dawn_features_list",
                self.prefs.disabled_dawn_features_list.clone(),
            )
        }
        fn enable_perf_data_collection(&self) -> bool {
            self.prefs.enable_perf_data_collection
        }
        fn read_message_pump_type(&self) -> Option<mojom::MessagePumpType> {
            self.read(
                "message_pump_type",
                message_pump_type_to_mojom(self.message_pump_type),
            )
        }
        fn enable_native_gpu_memory_buffers(&self) -> bool {
            self.prefs.enable_native_gpu_memory_buffers
        }
        fn force_separate_egl_display_for_webgl_testing(&self) -> bool {
            self.prefs.force_separate_egl_display_for_webgl_testing
        }
    }

    /// Preferences with a value that differs from the default in every field that
    /// `Read` sets. The fields that `Read` does not set keep their defaults.
    fn read_prefs() -> gpu::GpuPreferences {
        let d = gpu::GpuPreferences::default();
        gpu::GpuPreferences {
            disable_accelerated_video_decode: !d.disable_accelerated_video_decode,
            disable_accelerated_video_encode: !d.disable_accelerated_video_encode,
            gpu_startup_dialog: !d.gpu_startup_dialog,
            disable_gpu_watchdog: !d.disable_gpu_watchdog,
            gpu_sandbox_start_early: !d.gpu_sandbox_start_early,
            enable_low_latency_dxva: !d.enable_low_latency_dxva,
            enable_nv12_dxgi_video: !d.enable_nv12_dxgi_video,
            disable_software_rasterizer: !d.disable_software_rasterizer,
            log_gpu_control_list_decisions: !d.log_gpu_control_list_decisions,
            compile_shader_always_succeeds: !d.compile_shader_always_succeeds,
            disable_gl_error_limit: !d.disable_gl_error_limit,
            disable_glsl_translator: !d.disable_glsl_translator,
            disable_shader_name_hashing: !d.disable_shader_name_hashing,
            enable_gpu_command_logging: !d.enable_gpu_command_logging,
            enable_gpu_debugging: !d.enable_gpu_debugging,
            enable_gpu_service_logging_gpu: !d.enable_gpu_service_logging_gpu,
            enable_gpu_driver_debug_logging: !d.enable_gpu_driver_debug_logging,
            enforce_gl_minimums: !d.enforce_gl_minimums,
            force_gpu_mem_discardable_limit_bytes: 1 << 20,
            force_max_texture_size: 4096,
            gpu_program_cache_size: 1 << 16,
            disable_gpu_shader_disk_cache: !d.disable_gpu_shader_disk_cache,
            enable_threaded_texture_mailboxes: !d.enable_threaded_texture_mailboxes,
            gl_shader_interm_output: !d.gl_shader_interm_output,
            perform_graphite_precompilation: !d.perform_graphite_precompilation,
            enable_gpu_service_logging: !d.enable_gpu_service_logging,
            enable_gpu_service_tracing: !d.enable_gpu_service_tracing,
            use_passthrough_cmd_decoder: !d.use_passthrough_cmd_decoder,
            ignore_gpu_blocklist: !d.ignore_gpu_blocklist,
            ignored_gpu_blocklist_entries: vec![7, 9],
            watchdog_starts_backgrounded: !d.watchdog_starts_backgrounded,
            gr_context_type: gpu::GrContextType::Vulkan,
            fallback_gr_context_types: VecDeque::from([
                gpu::GrContextType::Gl,
                gpu::GrContextType::GraphiteDawn,
            ]),
            use_vulkan: gpu::VulkanImplementationName::Native,
            enable_vulkan_protected_memory: !d.enable_vulkan_protected_memory,
            disable_vulkan_surface: !d.disable_vulkan_surface,
            disable_vulkan_fallback_to_gl_for_testing: !d.disable_vulkan_fallback_to_gl_for_testing,
            vulkan_heap_memory_limit: 512,
            vulkan_sync_cpu_memory_limit: 256,
            enable_gpu_benchmarking_extension: !d.enable_gpu_benchmarking_extension,
            enable_webgpu: !d.enable_webgpu,
            enable_unsafe_webgpu: !d.enable_unsafe_webgpu,
            enable_webgpu_developer_features: !d.enable_webgpu_developer_features,
            enable_webgpu_experimental_features: !d.enable_webgpu_experimental_features,
            use_webgpu_adapter: gpu::WebGPUAdapterName::D3D11,
            use_webgpu_power_preference: gpu::WebGPUPowerPreference::ForceLowPower,
            force_webgpu_compat: !d.force_webgpu_compat,
            enable_dawn_backend_validation: gpu::DawnBackendValidationLevel::Partial,
            enabled_dawn_features_list: vec!["a".to_string(), "b".to_string()],
            disabled_dawn_features_list: vec!["c".to_string()],
            enable_perf_data_collection: !d.enable_perf_data_collection,
            enable_native_gpu_memory_buffers: !d.enable_native_gpu_memory_buffers,
            force_separate_egl_display_for_webgl_testing: !d
                .force_separate_egl_display_for_webgl_testing,
            ..d
        }
    }

    #[test]
    fn read_copies_every_field_that_the_data_view_has() {
        let prefs = read_prefs();
        assert_ne!(prefs, gpu::GpuPreferences::default());
        let data = FakeDataView {
            prefs: prefs.clone(),
            message_pump_type: MessagePumpType::Io,
            fail: None,
        };
        let mut out = gpu::GpuPreferences::default();
        let mut pump = MessagePumpType::Default;
        assert!(gpu_preferences_read(&data, &mut out, &mut pump));
        assert_eq!(out, prefs);
        assert_eq!(pump, MessagePumpType::Io);
        assert_eq!(message_pump_type(&pump), MessagePumpType::Io);
    }

    /// `StructTraitsTest.GpuPreferences` of `gpu/ipc/common/mojom_traits_unittest.cc`.
    /// The C++ test echoes the preferences through a mojo service. Here the fake
    /// data view takes the place of the serializer.
    #[test]
    fn gpu_preferences_echo_keeps_startup_dialog_watchdog_and_driver_logging() {
        let prefs = gpu::GpuPreferences {
            gpu_startup_dialog: true,
            disable_gpu_watchdog: true,
            enable_gpu_driver_debug_logging: true,
            ..gpu::GpuPreferences::default()
        };

        let data = FakeDataView::new(prefs);
        let mut echo = gpu::GpuPreferences::default();
        let mut pump = MessagePumpType::Default;
        assert!(gpu_preferences_read(&data, &mut echo, &mut pump));
        assert!(echo.gpu_startup_dialog);
        assert!(echo.disable_gpu_watchdog);
        assert!(echo.enable_gpu_driver_debug_logging);
    }

    #[test]
    fn read_fails_on_each_value_that_cannot_be_read() {
        for name in [
            "ignored_gpu_blocklist_entries",
            "gr_context_type",
            "fallback_gr_context_types",
            "use_vulkan",
            "use_webgpu_adapter",
            "use_webgpu_power_preference",
            "enable_dawn_backend_validation",
            "enabled_dawn_features_list",
            "disabled_dawn_features_list",
            "message_pump_type",
        ] {
            let data = FakeDataView {
                prefs: read_prefs(),
                message_pump_type: MessagePumpType::Ui,
                fail: Some(name),
            };
            let mut out = gpu::GpuPreferences::default();
            let mut pump = MessagePumpType::Default;
            assert!(!gpu_preferences_read(&data, &mut out, &mut pump), "{name}");
            assert_eq!(pump, MessagePumpType::Default, "{name}");
        }
    }

    #[test]
    fn read_stops_at_the_first_failing_value_and_keeps_the_fields_before_it() {
        let prefs = gpu::GpuPreferences {
            watchdog_starts_backgrounded: true,
            ignored_gpu_blocklist_entries: vec![3],
            enable_webgpu: true,
            ..gpu::GpuPreferences::default()
        };
        let data = FakeDataView {
            prefs,
            message_pump_type: MessagePumpType::Io,
            fail: Some("gr_context_type"),
        };
        let mut out = gpu::GpuPreferences::default();
        let mut pump = MessagePumpType::Default;
        assert!(!gpu_preferences_read(&data, &mut out, &mut pump));
        assert!(out.watchdog_starts_backgrounded);
        assert_eq!(out.ignored_gpu_blocklist_entries, vec![3]);
        assert_eq!(
            out.gr_context_type,
            gpu::GpuPreferences::default().gr_context_type
        );
        assert!(!out.enable_webgpu);
        assert_eq!(pump, MessagePumpType::Default);
    }

    #[test]
    fn message_pump_type_maps_to_the_mojom_names() {
        assert_eq!(
            message_pump_type_to_mojom(MessagePumpType::Default),
            mojom::MessagePumpType::Default
        );
        assert_eq!(
            message_pump_type_to_mojom(MessagePumpType::Ui),
            mojom::MessagePumpType::Ui
        );
        assert_eq!(
            message_pump_type_to_mojom(MessagePumpType::Custom),
            mojom::MessagePumpType::Custom
        );
        assert_eq!(
            message_pump_type_to_mojom(MessagePumpType::Io),
            mojom::MessagePumpType::Io
        );
        for value in [
            MessagePumpType::Default,
            MessagePumpType::Ui,
            MessagePumpType::Custom,
            MessagePumpType::Io,
        ] {
            assert_eq!(
                message_pump_type_from_mojom(message_pump_type_to_mojom(value)),
                value
            );
        }
    }

    #[test]
    fn dawn_backend_validation_level_round_trips() {
        for value in [
            gpu::DawnBackendValidationLevel::Disabled,
            gpu::DawnBackendValidationLevel::Partial,
            gpu::DawnBackendValidationLevel::Full,
        ] {
            assert_eq!(
                dawn_backend_validation_level_from_mojom(dawn_backend_validation_level_to_mojom(
                    value
                )),
                value
            );
        }
    }
}
