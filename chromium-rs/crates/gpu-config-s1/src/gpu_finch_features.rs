// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/config/gpu_finch_features.h` and `.cc`.
//!
//! Every feature, parameter and function of the header and of the `.cc` is
//! here, for the Linux and ChromeOS builds. The defaults of the features follow
//! the Linux build. The crate feature `chromeos` selects the ChromeOS defaults,
//! and `webgpu-on-vulkan-via-gl-interop` sets the build flag
//! `USE_WEBGPU_ON_VULKAN_VIA_GL_INTEROP`, which is not defined in this source
//! tree (it is off by default).
//!
//! Android, Windows, Apple and Fuchsia code is not ported. Those functions and
//! parameters exist only on those systems.
//!
//! The C++ functions read the global `base::FeatureList` and the global
//! Skia Graphite parameters. The Rust functions take the `FeatureList` as an
//! argument, and the Graphite parameters as a [`SkiaGraphiteParamsState`] that
//! the caller owns.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;

use crate::gpu_feature_info::GpuFeatureInfo;
use crate::gpu_feature_type::GpuFeatureType;
use crate::gpu_switches::{
    DISABLE_GPU_SHADER_DISK_CACHE, DISABLE_SKIA_GRAPHITE, DISABLE_SKIA_GRAPHITE_PRECOMPILATION,
    ENABLE_SKIA_GRAPHITE, ENABLE_SKIA_GRAPHITE_PRECOMPILATION,
};

/// `DCHECK_IS_ON()`. Chromium's DCHECKs are on in debug builds, as Rust's
/// debug assertions are.
const DCHECK_IS_ON: bool = cfg!(debug_assertions);

/// `IS_CHROMEOS` in the `BUILDFLAG` checks of this file. Set by the crate
/// feature `chromeos`; Linux is the default.
const IS_CHROMEOS: bool = cfg!(feature = "chromeos");

/// `USE_WEBGPU_ON_VULKAN_VIA_GL_INTEROP`. This build flag is not defined in
/// the source tree. Its value comes from the crate feature
/// `webgpu-on-vulkan-via-gl-interop`, which is off by default.
const USE_WEBGPU_ON_VULKAN_VIA_GL_INTEROP: bool = cfg!(feature = "webgpu-on-vulkan-via-gl-interop");

/// `WEBGPU_ENABLED` of this file on Linux and ChromeOS.
const WEBGPU_ENABLED: bool = IS_CHROMEOS || USE_WEBGPU_ON_VULKAN_VIA_GL_INTEROP;

// All features in alphabetical order, as in the header.

/// `features::kAggressiveShaderCacheLimits`. Disabled by default.
pub const AGGRESSIVE_SHADER_CACHE_LIMITS: Feature = Feature {
    name: "AggressiveShaderCacheLimits",
    enabled_by_default: false,
};

/// `features::kAlwaysExitOnContextLost`. Enabled by default.
pub const ALWAYS_EXIT_ON_CONTEXT_LOST: Feature = Feature {
    name: "AlwaysExitOnContextLost",
    enabled_by_default: true,
};

/// `features::kDefaultEnableGpuRasterization`. Enabled by default on ChromeOS
/// and where the WebGPU build flag is set. Disabled on Linux.
pub const DEFAULT_ENABLE_GPU_RASTERIZATION: Feature = Feature {
    name: "DefaultEnableGpuRasterization",
    enabled_by_default: IS_CHROMEOS || USE_WEBGPU_ON_VULKAN_VIA_GL_INTEROP,
};

/// `features::kEnableMSAAOnNewIntelGPUs`. Disabled on Linux and ChromeOS.
pub const ENABLE_MSAA_ON_NEW_INTEL_GPUS: Feature = Feature {
    name: "EnableMSAAOnNewIntelGPUs",
    enabled_by_default: false,
};

/// `features::kCapCommandBufferWaitPriority`. Disabled by default.
pub const CAP_COMMAND_BUFFER_WAIT_PRIORITY: Feature = Feature {
    name: "CapCommandBufferWaitPriority",
    enabled_by_default: false,
};

/// `features::kCommandBufferWaitHighPriorityDelay`: the `high_priority_delay`
/// parameter of `kCapCommandBufferWaitPriority`, 100 milliseconds.
pub const COMMAND_BUFFER_WAIT_HIGH_PRIORITY_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CAP_COMMAND_BUFFER_WAIT_PRIORITY,
    name: "high_priority_delay",
    default: TimeDelta::from_millis(100),
};

/// `features::kClearGrShaderDiskCacheOnInvalidPrefix`. Disabled by default.
pub const CLEAR_GR_SHADER_DISK_CACHE_ON_INVALID_PREFIX: Feature = Feature {
    name: "ClearGrShaderDiskCacheOnInvalidPrefix",
    enabled_by_default: false,
};

/// `features::kConditionallySkipGpuChannelFlush`. Disabled on ChromeOS and
/// enabled on Linux.
pub const CONDITIONALLY_SKIP_GPU_CHANNEL_FLUSH: Feature = Feature {
    name: "ConditionallySkipGpuChannelFlush",
    enabled_by_default: !IS_CHROMEOS,
};

/// `features::kGpuInitOptimization`. Disabled by default.
pub const GPU_INIT_OPTIMIZATION: Feature = Feature {
    name: "GpuInitOptimization",
    enabled_by_default: false,
};

/// `features::kGpuShaderDiskCache`. Enabled by default.
pub const GPU_SHADER_DISK_CACHE: Feature = Feature {
    name: "GpuShaderDiskCache",
    enabled_by_default: true,
};

/// `features::kForceEnableWebGpuInterop`. Disabled by default.
pub const FORCE_ENABLE_WEB_GPU_INTEROP: Feature = Feature {
    name: "ForceEnableWebGpuInterop",
    enabled_by_default: false,
};

/// `features::kEnableDrDc`. Disabled on Linux.
pub const ENABLE_DR_DC: Feature = Feature {
    name: "EnableDrDc",
    enabled_by_default: false,
};

/// `features::kWebGPUService`. Enabled where `WEBGPU_ENABLED` is set.
pub const WEBGPU_SERVICE: Feature = Feature {
    name: "WebGPUService",
    enabled_by_default: WEBGPU_ENABLED,
};

/// `features::kWebGPUDisabledToggles`: `DisabledToggles` of `kWebGPUService`,
/// with an empty default.
pub const WEBGPU_DISABLED_TOGGLES: FeatureParam<&'static str> = FeatureParam {
    feature: &WEBGPU_SERVICE,
    name: "DisabledToggles",
    default: "",
};

/// `features::kWebGPUEnabledToggles`: `EnabledToggles` of `kWebGPUService`,
/// with an empty default.
pub const WEBGPU_ENABLED_TOGGLES: FeatureParam<&'static str> = FeatureParam {
    feature: &WEBGPU_SERVICE,
    name: "EnabledToggles",
    default: "",
};

/// `features::kWebGPUUnsafeFeatures`: `UnsafeFeatures` of `kWebGPUService`,
/// with an empty default.
pub const WEBGPU_UNSAFE_FEATURES: FeatureParam<&'static str> = FeatureParam {
    feature: &WEBGPU_SERVICE,
    name: "UnsafeFeatures",
    default: "",
};

/// `features::kWGSLUnsafeFeatures`: `UnsafeWGSLFeatures` of `kWebGPUService`,
/// with an empty default.
pub const WGSL_UNSAFE_FEATURES: FeatureParam<&'static str> = FeatureParam {
    feature: &WEBGPU_SERVICE,
    name: "UnsafeWGSLFeatures",
    default: "",
};

/// `features::kWebGPUBlobCache`. Enabled where `WEBGPU_ENABLED` is set.
pub const WEBGPU_BLOB_CACHE: Feature = Feature {
    name: "WebGPUBlobCache",
    enabled_by_default: WEBGPU_ENABLED,
};

/// `features::kAAPMBlocksWebGPU`. Enabled by default.
pub const AAPM_BLOCKS_WEB_GPU: Feature = Feature {
    name: "AAPMBlocksWebGPU",
    enabled_by_default: true,
};

/// `features::kWebGPUEnableRangeAnalysisForRobustness`. Enabled by default.
pub const WEBGPU_ENABLE_RANGE_ANALYSIS_FOR_ROBUSTNESS: Feature = Feature {
    name: "WebGPUEnableRangeAnalysisForRobustness",
    enabled_by_default: true,
};

/// `features::kWebGPUAndroidOpenGLES`. Enabled by default.
pub const WEBGPU_ANDROID_OPENGLES: Feature = Feature {
    name: "WebGPUAndroidOpenGLES",
    enabled_by_default: true,
};

/// `features::kWebGPUUseSpirv14`. Enabled by default.
pub const WEBGPU_USE_SPIRV14: Feature = Feature {
    name: "WebGPUUseSpirv14",
    enabled_by_default: true,
};

/// `features::kWebGPUUseHLSL2021`. Enabled by default.
pub const WEBGPU_USE_HLSL2021: Feature = Feature {
    name: "WebGPUUseHLSL2021",
    enabled_by_default: true,
};

/// `features::kWebGPUUseDedicatedTransferBuffer`. Disabled by default.
pub const WEBGPU_USE_DEDICATED_TRANSFER_BUFFER: Feature = Feature {
    name: "WebGPUUseDedicatedTransferBuffer",
    enabled_by_default: false,
};

/// `features::kWebGPUSingleDawnInstance`. Disabled by default.
pub const WEBGPU_SINGLE_DAWN_INSTANCE: Feature = Feature {
    name: "WebGPUSingleDawnInstance",
    enabled_by_default: false,
};

/// `features::kWebGPUCompatibilityMode`. Enabled by default.
pub const WEBGPU_COMPATIBILITY_MODE: Feature = Feature {
    name: "WebGPUCompatibilityMode",
    enabled_by_default: true,
};

/// `features::kSkiaGraphite`. Enabled on Apple and Windows only.
pub const SKIA_GRAPHITE: Feature = Feature {
    name: "SkiaGraphite",
    enabled_by_default: false,
};

/// `features::kSkiaGraphiteWinIntel`. Disabled by default.
pub const SKIA_GRAPHITE_WIN_INTEL: Feature = Feature {
    name: "SkiaGraphiteWinIntel",
    enabled_by_default: false,
};

/// `features::kSkiaGraphiteWinQualcomm`. Disabled by default.
pub const SKIA_GRAPHITE_WIN_QUALCOMM: Feature = Feature {
    name: "SkiaGraphiteWinQualcomm",
    enabled_by_default: false,
};

/// `features::kUseStrongRefToSharedImageInterface`. Enabled by default.
pub const USE_STRONG_REF_TO_SHARED_IMAGE_INTERFACE: Feature = Feature {
    name: "UseStrongRefToSharedImageInterface",
    enabled_by_default: true,
};

/// `features::kUseAutomaticSyncTokenManagement`. Disabled by default.
pub const USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT: Feature = Feature {
    name: "UseAutomaticSyncTokenManagement",
    enabled_by_default: false,
};

/// `features::kSkiaGraphiteSmallPathAtlas`. Disabled by default.
pub const SKIA_GRAPHITE_SMALL_PATH_ATLAS: Feature = Feature {
    name: "SkiaGraphiteSmallPathAtlas",
    enabled_by_default: false,
};

/// `features::kSkiaGraphiteMinPathSizeForMsaa`: `min_path_size_for_msaa` of
/// `kSkiaGraphiteSmallPathAtlas`, with a default of 0.
pub const SKIA_GRAPHITE_MIN_PATH_SIZE_FOR_MSAA: FeatureParam<i32> = FeatureParam {
    feature: &SKIA_GRAPHITE_SMALL_PATH_ATLAS,
    name: "min_path_size_for_msaa",
    default: 0,
};

/// `features::kLateGraphiteFeatureCheck`. Enabled on Windows only.
pub const LATE_GRAPHITE_FEATURE_CHECK: Feature = Feature {
    name: "LateGraphiteFeatureCheck",
    enabled_by_default: false,
};

/// `features::kSkiaGraphitePrecompilation`. Disabled by default.
pub const SKIA_GRAPHITE_PRECOMPILATION: Feature = Feature {
    name: "SkiaGraphitePrecompilation",
    enabled_by_default: false,
};

/// `features::kSkiaGraphiteUsePersistentCache`. Enabled by default on Android
/// and Windows only, so disabled on Linux.
pub const SKIA_GRAPHITE_USE_PERSISTENT_CACHE: Feature = Feature {
    name: "SkiaGraphiteUsePersistentCache",
    enabled_by_default: false,
};

/// `features::kSkiaGraphiteDrawListLayer`. Disabled by default.
pub const SKIA_GRAPHITE_DRAW_LIST_LAYER: Feature = Feature {
    name: "SkiaGraphiteDrawListLayer",
    enabled_by_default: false,
};

/// `features::kGpuPersistentCache`. Enabled on Linux and ChromeOS.
pub const GPU_PERSISTENT_CACHE: Feature = Feature {
    name: "GpuPersistentCache",
    enabled_by_default: true,
};

/// `features::kGpuPersistentCacheMetadata`. Disabled by default.
pub const GPU_PERSISTENT_CACHE_METADATA: Feature = Feature {
    name: "GpuPersistentCacheMetadata",
    enabled_by_default: false,
};

/// `features::kGpuPersistentCacheMetadataPreloadCount`: `preload_count` of
/// `kGpuPersistentCacheMetadata`, with a default of 50.
pub const GPU_PERSISTENT_CACHE_METADATA_PRELOAD_COUNT: FeatureParam<i32> = FeatureParam {
    feature: &GPU_PERSISTENT_CACHE_METADATA,
    name: "preload_count",
    default: 50,
};

/// `features::kGpuPersistentCacheAsyncInitialize`. Disabled by default.
pub const GPU_PERSISTENT_CACHE_ASYNC_INITIALIZE: Feature = Feature {
    name: "GpuPersistentCacheAsyncInitialize",
    enabled_by_default: false,
};

/// `features::kIncreasedCmdBufferParseSlice`. Disabled by default.
pub const INCREASED_CMD_BUFFER_PARSE_SLICE: Feature = Feature {
    name: "IncreasedCmdBufferParseSlice",
    enabled_by_default: false,
};

/// `features::kPruneOldTransferCacheEntries`. Enabled by default.
pub const PRUNE_OLD_TRANSFER_CACHE_ENTRIES: Feature = Feature {
    name: "PruneOldTransferCacheEntries",
    enabled_by_default: true,
};

/// `features::kDeferredOverlaysRelease`. Its name is `DeferredOverlayRelease`.
/// Enabled by default.
pub const DEFERRED_OVERLAYS_RELEASE: Feature = Feature {
    name: "DeferredOverlayRelease",
    enabled_by_default: true,
};

/// `features::kGPUBlockListTestGroup`. Disabled by default.
pub const GPU_BLOCK_LIST_TEST_GROUP: Feature = Feature {
    name: "GPUBlockListTestGroup",
    enabled_by_default: false,
};

/// `features::kGPUBlockListTestGroupId`: `test_group` of
/// `kGPUBlockListTestGroup`, with a default of 0.
pub const GPU_BLOCK_LIST_TEST_GROUP_ID: FeatureParam<i32> = FeatureParam {
    feature: &GPU_BLOCK_LIST_TEST_GROUP,
    name: "test_group",
    default: 0,
};

/// `features::kGPUDriverBugListTestGroup`. Disabled by default.
pub const GPU_DRIVER_BUG_LIST_TEST_GROUP: Feature = Feature {
    name: "GPUDriverBugListTestGroup",
    enabled_by_default: false,
};

/// `features::kGPUDriverBugListTestGroupId`: `test_group` of
/// `kGPUDriverBugListTestGroup`, with a default of 0.
pub const GPU_DRIVER_BUG_LIST_TEST_GROUP_ID: FeatureParam<i32> = FeatureParam {
    feature: &GPU_DRIVER_BUG_LIST_TEST_GROUP,
    name: "test_group",
    default: 0,
};

/// `features::kSharedImageStubHighPriority`. Disabled by default, on Linux
/// and ChromeOS.
pub const SHARED_IMAGE_STUB_HIGH_PRIORITY: Feature = Feature {
    name: "SharedImageStubHighPriority",
    enabled_by_default: false,
};

/// `features::kRemoveGPULegacyIPC`. Disabled by default.
pub const REMOVE_GPU_LEGACY_IPC: Feature = Feature {
    name: "RemoveGPULegacyIPC",
    enabled_by_default: false,
};

/// `features::kSyncPointGraphValidation`. Disabled by default.
pub const SYNC_POINT_GRAPH_VALIDATION: Feature = Feature {
    name: "SyncPointGraphValidation",
    enabled_by_default: false,
};

/// `features::kANGLEPerContextBlobCache`. Disabled by default.
pub const ANGLE_PER_CONTEXT_BLOB_CACHE: Feature = Feature {
    name: "ANGLEPerContextBlobCache",
    enabled_by_default: false,
};

/// `features::kANGLETrimMemory`. Enabled by default.
pub const ANGLE_TRIM_MEMORY: Feature = Feature {
    name: "ANGLETrimMemory",
    enabled_by_default: true,
};

/// `features::kANGLETrimMemoryOnIdle`. Disabled by default.
pub const ANGLE_TRIM_MEMORY_ON_IDLE: Feature = Feature {
    name: "ANGLETrimMemoryOnIdle",
    enabled_by_default: false,
};

/// `features::kGraphiteContextIsThreadSafe`. Disabled by default.
pub const GRAPHITE_CONTEXT_IS_THREAD_SAFE: Feature = Feature {
    name: "GraphiteContextIsThreadSafe",
    enabled_by_default: false,
};

/// `features::kWebGLDeleteBuffersInBackground`. Disabled by default.
pub const WEBGL_DELETE_BUFFERS_IN_BACKGROUND: Feature = Feature {
    name: "WebGLDeleteBuffersInBackground",
    enabled_by_default: false,
};

/// `features::kAsyncWebGLCommandBufferTeardown`. Disabled by default.
pub const ASYNC_WEBGL_COMMAND_BUFFER_TEARDOWN: Feature = Feature {
    name: "AsyncWebGLCommandBufferTeardown",
    enabled_by_default: false,
};

/// `features::kConfigurableGPUWatchdogTimeout`. Disabled by default.
pub const CONFIGURABLE_GPU_WATCHDOG_TIMEOUT: Feature = Feature {
    name: "ConfigurableGPUWatchdogTimeout",
    enabled_by_default: false,
};

/// `features::kConfigurableGPUWatchdogTimeoutSeconds`:
/// `watchdog_timeout_seconds` of `kConfigurableGPUWatchdogTimeout`, with a
/// default of 30.
pub const CONFIGURABLE_GPU_WATCHDOG_TIMEOUT_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &CONFIGURABLE_GPU_WATCHDOG_TIMEOUT,
    name: "watchdog_timeout_seconds",
    default: 30,
};

/// `features::kSendGPUChannelEarly`. Disabled by default.
pub const SEND_GPU_CHANNEL_EARLY: Feature = Feature {
    name: "SendGPUChannelEarly",
    enabled_by_default: false,
};

/// `features::kSendGPUChannelEarlyTopChromeOnly`: `for_topchrome_webui_only`
/// of `kSendGPUChannelEarly`, with a default of false.
pub const SEND_GPU_CHANNEL_EARLY_TOP_CHROME_ONLY: FeatureParam<bool> = FeatureParam {
    feature: &SEND_GPU_CHANNEL_EARLY,
    name: "for_topchrome_webui_only",
    default: false,
};

/// `features::kVulkanImaginationMSAA`. Enabled by default.
pub const VULKAN_IMAGINATION_MSAA: Feature = Feature {
    name: "VulkanImaginationMSAA",
    enabled_by_default: true,
};

/// `features::kVulkanImaginationDiscardableMSAA`. Disabled by default.
pub const VULKAN_IMAGINATION_DISCARDABLE_MSAA: Feature = Feature {
    name: "VulkanImaginationDiscardableMSAA",
    enabled_by_default: false,
};

/// `features::kWrappedSkiaBackingExclusiveAccess`. Enabled by default.
pub const WRAPPED_SKIA_BACKING_EXCLUSIVE_ACCESS: Feature = Feature {
    name: "WrappedSkiaBackingExclusiveAccess",
    enabled_by_default: true,
};

/// `features::kEnforceProduceDawnBufferUsage`. Enabled by default.
pub const ENFORCE_PRODUCE_DAWN_BUFFER_USAGE: Feature = Feature {
    name: "EnforceProduceDawnBufferUsage",
    enabled_by_default: true,
};

/// `features::kBlockWebGL`. Disabled by default.
pub const BLOCK_WEB_GL: Feature = Feature {
    name: "BlockWebGL",
    enabled_by_default: false,
};

/// `features::SkiaGraphiteFeatureParams`: the parameters that Graphite reads.
/// The fields that exist only on Windows are not here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkiaGraphiteFeatureParams {
    /// Whether the Dawn "skip_validation" toggle is enabled for Skia Graphite.
    pub dawn_skip_validation: bool,
    /// Whether Dawn backend validation is enabled for Skia Graphite.
    pub dawn_backend_validation: bool,
    /// Whether Dawn backend debug labels are enabled for Skia Graphite.
    pub dawn_backend_debug_labels: bool,
    /// Enables automatic buffer mappings in Dawn's backend.
    pub dawn_enable_auto_map: bool,
    /// Maximum number of pending recordings before submitting to the GPU.
    pub max_pending_recordings: i32,
    /// Maximum number of pending commands before submitting to the GPU.
    pub max_pending_commands: i32,
    /// Maximum time since the last submit before a newly inserted recording
    /// forces a submit to the GPU.
    pub max_time_between_submits: TimeDelta,
    /// Whether to enable deferred submissions optimization (if possible).
    pub enable_deferred_submit: bool,
    /// Enables MSAA on newer Intel GPUs (Gen 11+).
    pub enable_msaa_on_newer_intel: bool,
}

impl Default for SkiaGraphiteFeatureParams {
    /// The C++ default member values. On Linux, `enable_deferred_submit` is
    /// `BUILDFLAG(IS_WIN)`, which is false.
    fn default() -> Self {
        Self {
            dawn_skip_validation: !DCHECK_IS_ON,
            dawn_backend_validation: false,
            dawn_backend_debug_labels: DCHECK_IS_ON,
            dawn_enable_auto_map: true,
            max_pending_recordings: 100,
            max_pending_commands: 500_000,
            max_time_between_submits: TimeDelta::from_millis(500),
            enable_deferred_submit: false,
            enable_msaa_on_newer_intel: true,
        }
    }
}

/// The process-global `g_skia_graphite_feature_params` and its
/// `GetGraphiteParamsInitFlag()`, owned by the caller.
#[derive(Clone, Debug, Default)]
pub struct SkiaGraphiteParamsState {
    params: SkiaGraphiteFeatureParams,
    initialized: bool,
}

impl SkiaGraphiteParamsState {
    /// A state that is not initialized, with the default parameters.
    pub fn new() -> Self {
        Self::default()
    }

    /// `GetGraphiteParamsInitFlag().IsSet()`.
    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// `InitSkiaGraphiteFeatureParams(feature)`. Does nothing once the state is
    /// initialized. With no feature, the defaults are used. With a feature, each
    /// parameter is read from it, and the default is the current value.
    pub fn init(&mut self, features: &FeatureList, feature: Option<&'static Feature>) {
        if self.initialized {
            return;
        }
        let Some(feature) = feature else {
            self.params = SkiaGraphiteFeatureParams::default();
            self.initialized = true;
            return;
        };
        let p = &mut self.params;
        p.dawn_skip_validation = FeatureParam {
            feature,
            name: "dawn_skip_validation",
            default: p.dawn_skip_validation,
        }
        .get(features);
        p.dawn_backend_validation = FeatureParam {
            feature,
            name: "dawn_backend_validation",
            default: p.dawn_backend_validation,
        }
        .get(features);
        p.dawn_backend_debug_labels = FeatureParam {
            feature,
            name: "dawn_backend_debug_labels",
            default: p.dawn_backend_debug_labels,
        }
        .get(features);
        p.dawn_enable_auto_map = FeatureParam {
            feature,
            name: "dawn_enable_auto_map",
            default: p.dawn_enable_auto_map,
        }
        .get(features);
        p.max_pending_recordings = FeatureParam {
            feature,
            name: "max_pending_recordings",
            default: p.max_pending_recordings,
        }
        .get(features);
        p.max_pending_commands = FeatureParam {
            feature,
            name: "max_pending_commands",
            default: p.max_pending_commands,
        }
        .get(features);
        p.max_time_between_submits = FeatureParam {
            feature,
            name: "max_time_between_submits",
            default: p.max_time_between_submits,
        }
        .get(features);
        p.enable_deferred_submit = FeatureParam {
            feature,
            name: "enable_deferred_submit",
            default: p.enable_deferred_submit,
        }
        .get(features);
        p.enable_msaa_on_newer_intel = FeatureParam {
            feature,
            name: "enable_msaa_on_newer_intel",
            default: p.enable_msaa_on_newer_intel,
        }
        .get(features);
        self.initialized = true;
    }

    /// `InitSkiaGraphiteDefaultParamsForTesting()`: marks the parameters as
    /// initialized with their defaults.
    pub fn init_default_params_for_testing(&mut self) {
        self.init(&FeatureList::default(), None);
    }

    /// `GetSkiaGraphiteFeatureParams()`. The C++ DCHECKs that the state is
    /// initialized; this returns the parameters in any case.
    pub fn params(&self) -> &SkiaGraphiteFeatureParams {
        debug_assert!(self.initialized, "Skia Graphite parameters not initialized");
        &self.params
    }
}

/// `features::SkiaGraphiteDawnSkipValidation()`.
pub fn skia_graphite_dawn_skip_validation(state: &SkiaGraphiteParamsState) -> bool {
    state.params().dawn_skip_validation
}

/// `features::SkiaGraphiteDawnBackendValidation()`.
pub fn skia_graphite_dawn_backend_validation(state: &SkiaGraphiteParamsState) -> bool {
    state.params().dawn_backend_validation
}

/// `features::SkiaGraphiteDawnBackendDebugLabels()`.
pub fn skia_graphite_dawn_backend_debug_labels(state: &SkiaGraphiteParamsState) -> bool {
    state.params().dawn_backend_debug_labels
}

/// `features::SkiaGraphiteDawnEnableAutoMap()`.
pub fn skia_graphite_dawn_enable_auto_map(state: &SkiaGraphiteParamsState) -> bool {
    state.params().dawn_enable_auto_map
}

/// `features::SkiaGraphiteMaxPendingRecordings()`.
pub fn skia_graphite_max_pending_recordings(state: &SkiaGraphiteParamsState) -> i32 {
    state.params().max_pending_recordings
}

/// `features::SkiaGraphiteMaxPendingCommands()`.
pub fn skia_graphite_max_pending_commands(state: &SkiaGraphiteParamsState) -> i32 {
    state.params().max_pending_commands
}

/// `features::SkiaGraphiteMaxTimeBetweenSubmits()`.
pub fn skia_graphite_max_time_between_submits(state: &SkiaGraphiteParamsState) -> TimeDelta {
    state.params().max_time_between_submits
}

/// `features::SkiaGraphiteEnableDeferredSubmit()`.
pub fn skia_graphite_enable_deferred_submit(state: &SkiaGraphiteParamsState) -> bool {
    state.params().enable_deferred_submit
}

/// `features::SkiaGraphiteEnableMSAAOnNewerIntel()`.
pub fn skia_graphite_enable_msaa_on_newer_intel(state: &SkiaGraphiteParamsState) -> bool {
    state.params().enable_msaa_on_newer_intel
}

/// The platform that `IsSkiaGraphiteSupportedByDevice()` checks. The Linux
/// build is [`Platform::Linux`]; a ChromeOS build is [`Platform::ChromeOs`]
/// with the result of `IsUsingVulkan()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// The Linux branch.
    Linux,
    /// The ChromeOS branch. `using_vulkan` is `IsUsingVulkan()`.
    ChromeOs { using_vulkan: bool },
}

/// `IsShaderDiskCacheEnabled`.
pub fn is_shader_disk_cache_enabled(command_line: &CommandLine, features: &FeatureList) -> bool {
    if command_line.has_switch(DISABLE_GPU_SHADER_DISK_CACHE) {
        return false;
    }
    features.is_enabled(&GPU_SHADER_DISK_CACHE)
}

/// `features::SkiaGraphiteUsesPersistentCache`.
pub fn skia_graphite_uses_persistent_cache(features: &FeatureList) -> bool {
    features.is_enabled(&SKIA_GRAPHITE_USE_PERSISTENT_CACHE)
}

/// `features::IsForceEnableWebGpuInterop` (Linux only in C++).
pub fn is_force_enable_web_gpu_interop(features: &FeatureList) -> bool {
    features.is_enabled(&FORCE_ENABLE_WEB_GPU_INTEROP)
}

/// `IsUsingThreadSafeMediaForWebView`. Only Android can use it, so this is
/// false on Linux and ChromeOS.
pub fn is_using_thread_safe_media_for_web_view() -> bool {
    false
}

/// `features::NeedThreadSafeAndroidMedia`.
pub fn need_thread_safe_android_media(features: &FeatureList) -> bool {
    should_enable_dr_dc(features) || is_using_thread_safe_media_for_web_view()
}

/// `IsSkiaGraphiteSupportedByDevice()`. The Linux branch is false. The ChromeOS
/// branch is `IsUsingVulkan()`. Other systems are not ported.
///
/// The C++ Linux branch writes a log line when the feature is enabled. This
/// port does not.
fn is_skia_graphite_supported_by_device(platform: Platform) -> bool {
    match platform {
        Platform::Linux => false,
        Platform::ChromeOs { using_vulkan } => using_vulkan,
    }
}

/// `features::IsSkiaGraphiteEnabled`. A `--disable-skia-graphite` switch wins,
/// then `--enable-skia-graphite` (which sets the default parameters), then the
/// device check, then the `kSkiaGraphite` feature.
pub fn is_skia_graphite_enabled(
    command_line: &CommandLine,
    features: &FeatureList,
    state: &mut SkiaGraphiteParamsState,
    platform: Platform,
) -> bool {
    if command_line.has_switch(DISABLE_SKIA_GRAPHITE) {
        return false;
    }
    if command_line.has_switch(ENABLE_SKIA_GRAPHITE) {
        // The flag is for testing, so the parameters are the defaults.
        state.init(features, None);
        return true;
    }
    if !is_skia_graphite_supported_by_device(platform) {
        return false;
    }
    if features.is_enabled(&SKIA_GRAPHITE) {
        state.init(features, Some(&SKIA_GRAPHITE));
        return true;
    }
    false
}

/// `features::IsSkiaGraphiteWinIntelEnabled`.
pub fn is_skia_graphite_win_intel_enabled(
    features: &FeatureList,
    state: &mut SkiaGraphiteParamsState,
) -> bool {
    if features.is_enabled(&SKIA_GRAPHITE_WIN_INTEL) {
        state.init(features, Some(&SKIA_GRAPHITE_WIN_INTEL));
        return true;
    }
    false
}

/// `features::IsSkiaGraphiteWinQualcommEnabled`.
pub fn is_skia_graphite_win_qualcomm_enabled(
    features: &FeatureList,
    state: &mut SkiaGraphiteParamsState,
) -> bool {
    if features.is_enabled(&SKIA_GRAPHITE_WIN_QUALCOMM) {
        state.init(features, Some(&SKIA_GRAPHITE_WIN_QUALCOMM));
        return true;
    }
    false
}

/// `features::IsDrDcEnabled`: the display compositor status in the GPU feature
/// info is enabled.
pub fn is_dr_dc_enabled(gpu_feature_info: &GpuFeatureInfo) -> bool {
    gpu_feature_info.is_feature_enabled(GpuFeatureType::DirectRenderingDisplayCompositor)
}

/// `features::ShouldEnableDrDc` on Linux and ChromeOS: the `kEnableDrDc`
/// feature. The Android checks are not ported.
pub fn should_enable_dr_dc(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_DR_DC)
}

/// `features::IsSkiaGraphitePrecompilationEnabled`.
pub fn is_skia_graphite_precompilation_enabled(
    command_line: &CommandLine,
    features: &FeatureList,
) -> bool {
    if command_line.has_switch(DISABLE_SKIA_GRAPHITE_PRECOMPILATION) {
        return false;
    }
    if command_line.has_switch(ENABLE_SKIA_GRAPHITE_PRECOMPILATION) {
        return true;
    }
    features.is_enabled(&SKIA_GRAPHITE_PRECOMPILATION)
}

/// `features::EnablePruneOldTransferCacheEntries`.
pub fn enable_prune_old_transfer_cache_entries(features: &FeatureList) -> bool {
    features.is_enabled(&PRUNE_OLD_TRANSFER_CACHE_ENTRIES)
}

/// `features::IsLegacyIpcDisabled`.
pub fn is_legacy_ipc_disabled(features: &FeatureList) -> bool {
    features.is_enabled(&REMOVE_GPU_LEGACY_IPC)
}

/// `features::IsSyncPointGraphValidationEnabled`.
pub fn is_sync_point_graph_validation_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SYNC_POINT_GRAPH_VALIDATION)
}

/// `features::IsGraphiteContextThreadSafe`.
pub fn is_graphite_context_thread_safe(features: &FeatureList) -> bool {
    features.is_enabled(&GRAPHITE_CONTEXT_IS_THREAD_SAFE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fl() -> FeatureList {
        FeatureList::default()
    }

    #[test]
    fn shader_disk_cache_follows_switch_and_feature() {
        let features = FeatureList::default();
        let plain = CommandLine::from_argv(["chrome"]);
        assert!(is_shader_disk_cache_enabled(&plain, &features));
        let disabled = CommandLine::from_argv(["chrome", "--disable-gpu-shader-disk-cache"]);
        assert!(!is_shader_disk_cache_enabled(&disabled, &features));
    }

    #[test]
    fn persistent_cache_is_off_on_linux_by_default() {
        let mut features = FeatureList::default();
        assert!(!skia_graphite_uses_persistent_cache(&features));
        features.set_enabled(&SKIA_GRAPHITE_USE_PERSISTENT_CACHE, true);
        assert!(skia_graphite_uses_persistent_cache(&features));
    }

    #[test]
    #[cfg(not(any(feature = "chromeos", feature = "webgpu-on-vulkan-via-gl-interop")))]
    fn linux_feature_defaults() {
        let f = fl();
        assert!(!f.is_enabled(&AGGRESSIVE_SHADER_CACHE_LIMITS));
        assert!(f.is_enabled(&ALWAYS_EXIT_ON_CONTEXT_LOST));
        assert!(!f.is_enabled(&DEFAULT_ENABLE_GPU_RASTERIZATION));
        assert!(!f.is_enabled(&ENABLE_MSAA_ON_NEW_INTEL_GPUS));
        assert!(f.is_enabled(&CONDITIONALLY_SKIP_GPU_CHANNEL_FLUSH));
        assert!(!f.is_enabled(&WEBGPU_SERVICE));
        assert!(!f.is_enabled(&WEBGPU_BLOB_CACHE));
        assert!(!f.is_enabled(&SKIA_GRAPHITE));
        assert!(!f.is_enabled(&LATE_GRAPHITE_FEATURE_CHECK));
        assert!(f.is_enabled(&GPU_PERSISTENT_CACHE));
        assert!(f.is_enabled(&DEFERRED_OVERLAYS_RELEASE));
        assert_eq!(DEFERRED_OVERLAYS_RELEASE.name, "DeferredOverlayRelease");
        assert!(f.is_enabled(&ANGLE_TRIM_MEMORY));
        assert!(f.is_enabled(&VULKAN_IMAGINATION_MSAA));
        assert!(!f.is_enabled(&BLOCK_WEB_GL));
    }

    #[test]
    #[cfg(feature = "chromeos")]
    fn chromeos_feature_defaults() {
        let f = fl();
        assert!(f.is_enabled(&DEFAULT_ENABLE_GPU_RASTERIZATION));
        assert!(!f.is_enabled(&CONDITIONALLY_SKIP_GPU_CHANNEL_FLUSH));
        assert!(f.is_enabled(&WEBGPU_SERVICE));
        assert!(f.is_enabled(&WEBGPU_BLOB_CACHE));
        assert!(!f.is_enabled(&SKIA_GRAPHITE));
        assert!(!f.is_enabled(&SHARED_IMAGE_STUB_HIGH_PRIORITY));
    }

    #[test]
    fn feature_params_have_c_plus_plus_defaults() {
        let f = fl();
        assert_eq!(
            COMMAND_BUFFER_WAIT_HIGH_PRIORITY_DELAY.get(&f),
            TimeDelta::from_millis(100)
        );
        assert_eq!(SKIA_GRAPHITE_MIN_PATH_SIZE_FOR_MSAA.get(&f), 0);
        assert_eq!(GPU_PERSISTENT_CACHE_METADATA_PRELOAD_COUNT.get(&f), 50);
        assert_eq!(GPU_BLOCK_LIST_TEST_GROUP_ID.get(&f), 0);
        assert_eq!(GPU_DRIVER_BUG_LIST_TEST_GROUP_ID.get(&f), 0);
        assert_eq!(CONFIGURABLE_GPU_WATCHDOG_TIMEOUT_SECONDS.get(&f), 30);
        assert!(!SEND_GPU_CHANNEL_EARLY_TOP_CHROME_ONLY.get(&f));
        assert_eq!(WEBGPU_DISABLED_TOGGLES.get_string(&f), "");
        assert_eq!(WGSL_UNSAFE_FEATURES.get_string(&f), "");
    }

    #[test]
    fn string_params_are_read_only_when_the_feature_is_on() {
        // The feature is on by default on ChromeOS, so it is turned off first.
        let mut f = fl();
        f.set_enabled(&WEBGPU_SERVICE, false);
        f.set_param(&WEBGPU_SERVICE, "DisabledToggles", "a,b");
        assert_eq!(WEBGPU_DISABLED_TOGGLES.get_string(&f), "");
        f.set_enabled(&WEBGPU_SERVICE, true);
        assert_eq!(WEBGPU_DISABLED_TOGGLES.get_string(&f), "a,b");
        assert_eq!(WEBGPU_ENABLED_TOGGLES.get_string(&f), "");
    }

    #[test]
    fn int_param_reads_value_when_feature_is_on() {
        let mut f = fl();
        f.set_enabled(&GPU_PERSISTENT_CACHE_METADATA, true);
        f.set_param(&GPU_PERSISTENT_CACHE_METADATA, "preload_count", "7");
        assert_eq!(GPU_PERSISTENT_CACHE_METADATA_PRELOAD_COUNT.get(&f), 7);
    }

    #[test]
    fn default_graphite_params_match_the_cpp_defaults() {
        let p = SkiaGraphiteFeatureParams::default();
        assert_eq!(p.dawn_skip_validation, !cfg!(debug_assertions));
        assert!(!p.dawn_backend_validation);
        assert_eq!(p.dawn_backend_debug_labels, cfg!(debug_assertions));
        assert!(p.dawn_enable_auto_map);
        assert_eq!(p.max_pending_recordings, 100);
        assert_eq!(p.max_pending_commands, 500_000);
        assert_eq!(p.max_time_between_submits, TimeDelta::from_millis(500));
        assert!(!p.enable_deferred_submit);
        assert!(p.enable_msaa_on_newer_intel);
    }

    #[test]
    fn state_reads_params_from_the_feature_once() {
        let mut f = fl();
        f.set_enabled(&SKIA_GRAPHITE, true);
        f.set_param(&SKIA_GRAPHITE, "max_pending_recordings", "7");
        f.set_param(&SKIA_GRAPHITE, "enable_msaa_on_newer_intel", "false");
        let mut state = SkiaGraphiteParamsState::new();
        assert!(!state.is_initialized());
        state.init(&f, Some(&SKIA_GRAPHITE));
        assert!(state.is_initialized());
        assert_eq!(skia_graphite_max_pending_recordings(&state), 7);
        assert!(!skia_graphite_enable_msaa_on_newer_intel(&state));
        assert_eq!(skia_graphite_max_pending_commands(&state), 500_000);

        // The first initialization wins.
        f.set_param(&SKIA_GRAPHITE, "max_pending_recordings", "9");
        state.init(&f, Some(&SKIA_GRAPHITE));
        assert_eq!(skia_graphite_max_pending_recordings(&state), 7);
    }

    #[test]
    fn default_params_for_testing_are_the_defaults() {
        let mut state = SkiaGraphiteParamsState::new();
        state.init_default_params_for_testing();
        assert!(state.is_initialized());
        assert_eq!(*state.params(), SkiaGraphiteFeatureParams::default());
        assert_eq!(
            skia_graphite_max_time_between_submits(&state),
            TimeDelta::from_millis(500)
        );
    }

    #[test]
    fn skia_graphite_switches_and_device_check() {
        let f = fl();
        let mut state = SkiaGraphiteParamsState::new();
        let disable = CommandLine::from_argv(["chrome", "--disable-skia-graphite"]);
        assert!(!is_skia_graphite_enabled(
            &disable,
            &f,
            &mut state,
            Platform::Linux
        ));
        assert!(!state.is_initialized());

        let enable = CommandLine::from_argv(["chrome", "--enable-skia-graphite"]);
        assert!(is_skia_graphite_enabled(
            &enable,
            &f,
            &mut state,
            Platform::Linux
        ));
        assert!(state.is_initialized());

        // Linux does not support Graphite by the feature alone.
        let plain = CommandLine::from_argv(["chrome"]);
        let mut f2 = fl();
        f2.set_enabled(&SKIA_GRAPHITE, true);
        let mut state2 = SkiaGraphiteParamsState::new();
        assert!(!is_skia_graphite_enabled(
            &plain,
            &f2,
            &mut state2,
            Platform::Linux
        ));
        assert!(!state2.is_initialized());
    }

    #[test]
    fn skia_graphite_chromeos_uses_vulkan() {
        let mut f = fl();
        f.set_enabled(&SKIA_GRAPHITE, true);
        f.set_param(&SKIA_GRAPHITE, "max_pending_commands", "42");
        let plain = CommandLine::from_argv(["chrome"]);
        let mut state = SkiaGraphiteParamsState::new();
        let vulkan_off = Platform::ChromeOs {
            using_vulkan: false,
        };
        assert!(!is_skia_graphite_enabled(
            &plain, &f, &mut state, vulkan_off
        ));
        let vulkan_on = Platform::ChromeOs { using_vulkan: true };
        assert!(is_skia_graphite_enabled(&plain, &f, &mut state, vulkan_on));
        assert_eq!(skia_graphite_max_pending_commands(&state), 42);
    }

    #[test]
    fn win_intel_and_qualcomm_initialize_from_their_feature() {
        let mut f = fl();
        let mut state = SkiaGraphiteParamsState::new();
        assert!(!is_skia_graphite_win_intel_enabled(&f, &mut state));
        assert!(!is_skia_graphite_win_qualcomm_enabled(&f, &mut state));
        assert!(!state.is_initialized());

        f.set_enabled(&SKIA_GRAPHITE_WIN_QUALCOMM, true);
        f.set_param(&SKIA_GRAPHITE_WIN_QUALCOMM, "max_pending_recordings", "3");
        assert!(is_skia_graphite_win_qualcomm_enabled(&f, &mut state));
        assert!(state.is_initialized());
        assert_eq!(skia_graphite_max_pending_recordings(&state), 3);
    }

    #[test]
    fn precompilation_switches_override_the_feature() {
        let f = fl();
        let plain = CommandLine::from_argv(["chrome"]);
        assert!(!is_skia_graphite_precompilation_enabled(&plain, &f));
        let on = CommandLine::from_argv(["chrome", "--enable-skia-graphite-precompilation"]);
        assert!(is_skia_graphite_precompilation_enabled(&on, &f));
        let off = CommandLine::from_argv([
            "chrome",
            "--enable-skia-graphite-precompilation",
            "--disable-skia-graphite-precompilation",
        ]);
        assert!(!is_skia_graphite_precompilation_enabled(&off, &f));
        let mut f2 = fl();
        f2.set_enabled(&SKIA_GRAPHITE_PRECOMPILATION, true);
        assert!(is_skia_graphite_precompilation_enabled(&plain, &f2));
    }

    #[test]
    fn dr_dc_and_thread_safe_media() {
        let mut f = fl();
        assert!(!should_enable_dr_dc(&f));
        assert!(!need_thread_safe_android_media(&f));
        f.set_enabled(&ENABLE_DR_DC, true);
        assert!(should_enable_dr_dc(&f));
        assert!(need_thread_safe_android_media(&f));
        assert!(!is_using_thread_safe_media_for_web_view());

        let mut info = GpuFeatureInfo::default();
        assert!(!is_dr_dc_enabled(&info));
        info.status_values[GpuFeatureType::DirectRenderingDisplayCompositor as usize] =
            crate::gpu_feature_info::GpuFeatureStatus::Enabled;
        assert!(is_dr_dc_enabled(&info));
    }

    #[test]
    fn simple_feature_queries() {
        let mut f = fl();
        assert!(!is_force_enable_web_gpu_interop(&f));
        f.set_enabled(&FORCE_ENABLE_WEB_GPU_INTEROP, true);
        assert!(is_force_enable_web_gpu_interop(&f));

        assert!(enable_prune_old_transfer_cache_entries(&fl()));
        assert!(!is_legacy_ipc_disabled(&fl()));
        assert!(!is_sync_point_graph_validation_enabled(&fl()));
        assert!(!is_graphite_context_thread_safe(&fl()));
        let mut g = fl();
        g.set_enabled(&REMOVE_GPU_LEGACY_IPC, true);
        assert!(is_legacy_ipc_disabled(&g));
    }
}
