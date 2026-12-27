// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/gpu_blocklist.h` and `.cc`.
//!
//! The GPU blocklist decides whether the on-device model may use the GPU. The
//! checks that need the GPU library are traits here, because the library and
//! the GPU headers (`gpu/config/gpu_info.h`, `gpu_util.h`,
//! `webgpu_blocklist_impl.h`) are not in any crate:
//!
//! - [`GpuInfo`] is `gpu::GPUInfo` with the one query that this file makes.
//! - [`GpuInfoCollector`] is `gpu::CollectBasicGraphicsInfo`.
//! - [`WebGpuBlocklist`] is `gpu::IsWebGPUAdapterBlocklisted`.
//! - [`GpuAdapterSource`] is `ChromeML::QueryGPUAdapter`, which calls back with
//!   a Dawn adapter, seen through [`WebGpuAdapter`].
//!
//! The logic of this file is ported as written in the C++.

use std::sync::{Mutex, MutexGuard};

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::metrics::Histograms;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::GpuBlockedReason;
use services_webnn_s1::on_device_model_features::ON_DEVICE_MODEL_PERFORMANCE_PARAMS;

/// `ml::DeviceInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub gpu_blocked_reason: GpuBlockedReason,
    pub vendor_id: i32,
    pub device_id: i32,
    pub driver_version: String,
    pub supports_fp16: bool,
}

impl Default for DeviceInfo {
    /// The C++ default: `kGpuConfigError`, and zero or empty values.
    fn default() -> Self {
        DeviceInfo {
            gpu_blocked_reason: GpuBlockedReason::kGpuConfigError,
            vendor_id: 0,
            device_id: 0,
            driver_version: String::new(),
            supports_fp16: false,
        }
    }
}

/// `WebGPUBlocklistReason`, the reasons that the blocklist check ignores.
///
/// Only the values that this file uses, with the numbers of
/// `gpu/config/webgpu_blocklist_impl.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebGpuBlocklistReason(pub u32);

impl WebGpuBlocklistReason {
    pub const INDIRECT_COMPUTE_ROOT_CONSTANTS: Self = Self(1 << 3);
    pub const CONSTEVAL_22ND_BIT: Self = Self(1 << 4);
    pub const QUALCOMM_WINDOWS: Self = Self(1 << 6);
    pub const STRING_PATTERN_QUALCOMM_WINDOWS: Self = Self(1 << 7);
}

impl std::ops::BitOr for WebGpuBlocklistReason {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// `gpu::GPUInfo::GPUDevice`, the fields that this file reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuDevice {
    pub vendor_id: u32,
    pub device_id: u32,
    pub driver_version: String,
    /// `IsSoftwareRenderer()`, which the GPU library computes.
    pub is_software_renderer: bool,
}

/// `gpu::GPUInfo`: the GPUs of the system.
pub trait GpuInfo {
    /// `GetGpuByPreference(gl::GpuPreference::kHighPerformance)`: `None` when
    /// there is no such GPU.
    fn gpu_by_high_performance(&self) -> Option<&GpuDevice>;

    /// `active_gpu()`.
    fn active_gpu(&self) -> &GpuDevice;
}

/// `gpu::CollectBasicGraphicsInfo`: collects the GPU information of the
/// system. It is the library's job, so it is a trait.
pub trait GpuInfoCollector {
    fn collect_basic_graphics_info(&self) -> Box<dyn GpuInfo>;
}

/// `WGPUAdapterInfo`, with the fields that the blocklist uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdapterInfo {
    /// `description`: the driver version.
    pub description: String,
    pub vendor_id: u32,
    pub device_id: u32,
    /// `adapterType == wgpu::AdapterType::CPU`, computed by the binding of
    /// the library.
    pub is_cpu_adapter: bool,
}

/// A Dawn adapter, `wgpu::Adapter`, as the query callback sees it.
pub trait WebGpuAdapter {
    /// `HasFeature(wgpu::FeatureName::ShaderF16)`.
    fn has_shader_f16(&self) -> bool;

    /// `GetInfo(&info)`.
    fn info(&self) -> AdapterInfo;
}

/// `gpu::IsWebGPUAdapterBlocklisted`.
pub trait WebGpuBlocklist {
    /// The check for a `wgpu::AdapterInfo`.
    fn is_adapter_info_blocklisted(
        &self,
        info: &AdapterInfo,
        blocklist_string: &str,
        ignores: WebGpuBlocklistReason,
    ) -> bool;

    /// The check for a `wgpu::Adapter`.
    fn is_adapter_blocklisted(
        &self,
        adapter: &dyn WebGpuAdapter,
        blocklist_string: &str,
        ignores: WebGpuBlocklistReason,
    ) -> bool;
}

/// `ChromeML::QueryGPUAdapter`: the part of the library API that this file
/// calls.
pub trait GpuAdapterSource {
    /// Calls `adapter_callback` with the adapter, and returns whether the query
    /// succeeded. The callback may not be called when the query fails.
    fn query_gpu_adapter(&self, adapter_callback: &mut dyn FnMut(&dyn WebGpuAdapter)) -> bool;
}

/// `ml::LogGpuBlocked`: records the GPU blocklist result in the histogram
/// `OnDeviceModel.GpuBlockedReason`.
///
/// The C++ records to the process-wide metrics. Here the sink is passed in.
pub fn log_gpu_blocked(histograms: &Histograms, reason: GpuBlockedReason) {
    histograms.record("OnDeviceModel.GpuBlockedReason", reason as i64);
}

/// `ml::kOnDeviceModelAllowGpuForTesting`. The C++ `BASE_FEATURE` name is the
/// identifier without the leading `k`.
pub static ALLOW_GPU_FOR_TESTING: Feature = Feature {
    name: "OnDeviceModelAllowGpuForTesting",
    enabled_by_default: false,
};

/// The default of `kGpuBlockList`, for Linux. The ChromeOS and other platform
/// branches of the C++ are the same text.
const GPU_BLOCK_LIST_DEFAULT: &str = concat!(
    // Linux. See b/456603738.
    "8086:64a0|8086:e20b|",
    // These devices are nearly always crashing or have very low performance.
    "8086:412|8086:a16|8086:41e|8086:416|8086:402|8086:166|8086:1616|8086:22b1|",
    "8086:22b0|8086:1916|8086:5a84|8086:5a85|8086:416|",
    "8086:*:*10.18.15.*|",
    "8086:*:*31.0.101.4824*|8086:*:*31.0.101.4676*|8086:*:*20.19.15.4835*|",
    "8086:*:*25.20.100.*|8086:*:*26.20.100.*|8086:*:*27.20.100.*|",
    "8086:*:*30.0.101.3111*|8086:*:*31.0.101.4826*|8086:*:*31.0.101.4672*|",
    // Microsoft WARP (software-rendering).
    "1414:8c"
);

/// `kGpuBlockList`: the list of blocked devices. It is a parameter named
/// `on_device_model_gpu_block_list` of the feature
/// `kOnDeviceModelPerformanceParams`. A string parameter is read directly,
/// since `FeatureParam` in `chromium-base` takes only types that parse.
fn gpu_block_list(features: &FeatureList) -> String {
    if !features.is_enabled(&ON_DEVICE_MODEL_PERFORMANCE_PARAMS) {
        return GPU_BLOCK_LIST_DEFAULT.to_owned();
    }
    features
        .param(
            &ON_DEVICE_MODEL_PERFORMANCE_PARAMS,
            "on_device_model_gpu_block_list",
        )
        .unwrap_or(GPU_BLOCK_LIST_DEFAULT)
        .to_owned()
}

/// The reasons that the first check ignores. The C++ `kIgnoreReasons`.
fn ignore_reasons() -> WebGpuBlocklistReason {
    WebGpuBlocklistReason::INDIRECT_COMPUTE_ROOT_CONSTANTS
        | WebGpuBlocklistReason::CONSTEVAL_22ND_BIT
        | WebGpuBlocklistReason::QUALCOMM_WINDOWS
        | WebGpuBlocklistReason::STRING_PATTERN_QUALCOMM_WINDOWS
}

/// `QueryDeviceInfoWithGpuInfo(api, gpu_info)`.
///
/// The crash key `ChromeML-blocklist` that the C++ sets is not set here.
pub fn query_device_info_with_gpu_info(
    api: &dyn GpuAdapterSource,
    blocklist: &dyn WebGpuBlocklist,
    blocklist_string: &str,
    gpu_info: &dyn GpuInfo,
) -> DeviceInfo {
    let ignores = ignore_reasons();

    // Take a first pass at checking the blocklist. Creating a wgpu::Adapter
    // can crash in some situations, so use GpuInfo to avoid this. Using
    // wgpu::Adapter should be more accurate, so also check that later.
    let device = gpu_info
        .gpu_by_high_performance()
        .unwrap_or_else(|| gpu_info.active_gpu());

    let mut query_device_info = DeviceInfo {
        vendor_id: device.vendor_id as i32,
        device_id: device.device_id as i32,
        driver_version: device.driver_version.clone(),
        ..DeviceInfo::default()
    };

    if device.is_software_renderer {
        query_device_info.gpu_blocked_reason = GpuBlockedReason::kBlocklistedForCpuAdapter;
        return query_device_info;
    }

    let adapter_info = AdapterInfo {
        description: device.driver_version.clone(),
        vendor_id: device.vendor_id,
        device_id: device.device_id,
        is_cpu_adapter: false,
    };
    if blocklist.is_adapter_info_blocklisted(&adapter_info, blocklist_string, ignores) {
        query_device_info.gpu_blocked_reason = GpuBlockedReason::kBlocklisted;
        return query_device_info;
    }

    // The C++ `if (!api.QueryGPUAdapter(...)) { LOG(ERROR) ...; return ...; }`
    // returns the same value as the success path, so the result of the query
    // only changes the log. The log is not ported.
    let _query_succeeded = api.query_gpu_adapter(&mut |adapter: &dyn WebGpuAdapter| {
        query_device_info.supports_fp16 = adapter.has_shader_f16();
        let info = adapter.info();
        query_device_info.vendor_id = info.vendor_id as i32;
        query_device_info.device_id = info.device_id as i32;
        query_device_info.driver_version = info.description.clone();
        // The crash key `ChromeML-device` is not set here.
        if blocklist.is_adapter_blocklisted(adapter, blocklist_string, ignores) {
            query_device_info.gpu_blocked_reason = if info.is_cpu_adapter {
                GpuBlockedReason::kBlocklistedForCpuAdapter
            } else {
                GpuBlockedReason::kBlocklisted
            };
        } else {
            query_device_info.gpu_blocked_reason = GpuBlockedReason::kNotBlocked;
        }
    });

    query_device_info
}

/// The process-wide cache of `QueryDeviceInfo`. The C++ is a `NoDestructor`.
static CACHE: Mutex<DeviceInfo> = Mutex::new(DeviceInfo {
    gpu_blocked_reason: GpuBlockedReason::kGpuConfigError,
    vendor_id: 0,
    device_id: 0,
    driver_version: String::new(),
    supports_fp16: false,
});

/// `QueryDeviceInfoInternal(api)`: collects the GPU information, then checks
/// the blocklist.
fn query_device_info_internal(
    api: &dyn GpuAdapterSource,
    collector: &dyn GpuInfoCollector,
    blocklist: &dyn WebGpuBlocklist,
    features: &FeatureList,
) -> DeviceInfo {
    let gpu_info = collector.collect_basic_graphics_info();
    let blocklist_string = gpu_block_list(features);
    query_device_info_with_gpu_info(api, blocklist, &blocklist_string, gpu_info.as_ref())
}

/// `QueryDeviceInfo(api, log_histogram)`.
///
/// `features` is the feature list that `base::FeatureList::IsEnabled` reads in
/// C++. The C++ reads the process-wide list, which is passed in here.
pub fn query_device_info(
    api: &dyn GpuAdapterSource,
    collector: &dyn GpuInfoCollector,
    blocklist: &dyn WebGpuBlocklist,
    features: &FeatureList,
    histograms: &Histograms,
    log_histogram: bool,
) -> DeviceInfo {
    if features.is_enabled(&ALLOW_GPU_FOR_TESTING) {
        // Each test can use its own override. Don't use cache.
        return DeviceInfo {
            gpu_blocked_reason: GpuBlockedReason::kNotBlocked,
            supports_fp16: true,
            ..DeviceInfo::default()
        };
    }

    let mut cache: MutexGuard<'_, DeviceInfo> = match CACHE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if cache.gpu_blocked_reason == GpuBlockedReason::kGpuConfigError {
        *cache = query_device_info_internal(api, collector, blocklist, features);
    }

    if log_histogram {
        log_gpu_blocked(histograms, cache.gpu_blocked_reason);
    }
    cache.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A GPU list with a high-performance GPU, or none.
    struct FakeGpuInfo {
        high_performance: Option<GpuDevice>,
        active: GpuDevice,
    }

    impl GpuInfo for FakeGpuInfo {
        fn gpu_by_high_performance(&self) -> Option<&GpuDevice> {
            self.high_performance.as_ref()
        }

        fn active_gpu(&self) -> &GpuDevice {
            &self.active
        }
    }

    /// Blocks every adapter whose driver version contains "blocked".
    struct FakeBlocklist;

    impl WebGpuBlocklist for FakeBlocklist {
        fn is_adapter_info_blocklisted(
            &self,
            info: &AdapterInfo,
            _blocklist_string: &str,
            _ignores: WebGpuBlocklistReason,
        ) -> bool {
            info.description.contains("blocked")
        }

        fn is_adapter_blocklisted(
            &self,
            adapter: &dyn WebGpuAdapter,
            _blocklist_string: &str,
            _ignores: WebGpuBlocklistReason,
        ) -> bool {
            adapter.info().description.contains("blocked")
        }
    }

    struct FakeAdapter {
        info: AdapterInfo,
        shader_f16: bool,
    }

    impl WebGpuAdapter for FakeAdapter {
        fn has_shader_f16(&self) -> bool {
            self.shader_f16
        }

        fn info(&self) -> AdapterInfo {
            self.info.clone()
        }
    }

    /// Calls the callback with one adapter, or with none when `succeed` is
    /// false. Counts the queries.
    struct FakeSource {
        adapter: Option<FakeAdapter>,
        queries: std::cell::Cell<u32>,
    }

    impl GpuAdapterSource for FakeSource {
        fn query_gpu_adapter(&self, adapter_callback: &mut dyn FnMut(&dyn WebGpuAdapter)) -> bool {
            self.queries.set(self.queries.get() + 1);
            match &self.adapter {
                Some(adapter) => {
                    adapter_callback(adapter);
                    true
                }
                None => false,
            }
        }
    }

    fn device(vendor_id: u32, device_id: u32, driver: &str) -> GpuDevice {
        GpuDevice {
            vendor_id,
            device_id,
            driver_version: driver.to_owned(),
            is_software_renderer: false,
        }
    }

    fn adapter(vendor_id: u32, device_id: u32, driver: &str, cpu: bool) -> FakeAdapter {
        FakeAdapter {
            info: AdapterInfo {
                description: driver.to_owned(),
                vendor_id,
                device_id,
                is_cpu_adapter: cpu,
            },
            shader_f16: true,
        }
    }

    #[test]
    fn software_renderer_is_blocked_for_cpu_adapter_without_query() {
        let mut gpu = device(0x1414, 0x8c, "warp");
        gpu.is_software_renderer = true;
        let info = FakeGpuInfo {
            high_performance: Some(gpu),
            active: device(0, 0, ""),
        };
        let source = FakeSource {
            adapter: Some(adapter(1, 2, "ok", false)),
            queries: std::cell::Cell::new(0),
        };
        let result = query_device_info_with_gpu_info(&source, &FakeBlocklist, "", &info);
        assert_eq!(
            result.gpu_blocked_reason,
            GpuBlockedReason::kBlocklistedForCpuAdapter
        );
        assert_eq!(result.vendor_id, 0x1414);
        assert_eq!(result.device_id, 0x8c);
        assert_eq!(result.driver_version, "warp");
        assert_eq!(source.queries.get(), 0);
    }

    #[test]
    fn blocked_driver_is_blocked_before_the_adapter_query() {
        let info = FakeGpuInfo {
            high_performance: Some(device(0x8086, 0x412, "blocked-driver")),
            active: device(0, 0, ""),
        };
        let source = FakeSource {
            adapter: Some(adapter(1, 2, "ok", false)),
            queries: std::cell::Cell::new(0),
        };
        let result = query_device_info_with_gpu_info(&source, &FakeBlocklist, "", &info);
        assert_eq!(result.gpu_blocked_reason, GpuBlockedReason::kBlocklisted);
        assert_eq!(result.vendor_id, 0x8086);
        assert_eq!(result.device_id, 0x412);
        assert_eq!(source.queries.get(), 0);
    }

    #[test]
    fn active_gpu_is_used_without_a_high_performance_gpu() {
        let info = FakeGpuInfo {
            high_performance: None,
            active: device(0x10de, 0x1f, "active-driver"),
        };
        let source = FakeSource {
            adapter: Some(adapter(0x10de, 0x20, "adapter-driver", false)),
            queries: std::cell::Cell::new(0),
        };
        let result = query_device_info_with_gpu_info(&source, &FakeBlocklist, "", &info);
        assert_eq!(result.gpu_blocked_reason, GpuBlockedReason::kNotBlocked);
        assert_eq!(result.vendor_id, 0x10de);
        assert_eq!(result.device_id, 0x20);
        assert_eq!(result.driver_version, "adapter-driver");
        assert!(result.supports_fp16);
        assert_eq!(source.queries.get(), 1);
    }

    #[test]
    fn blocked_adapter_of_cpu_type_is_blocked_for_cpu_adapter() {
        let info = FakeGpuInfo {
            high_performance: Some(device(1, 2, "fine")),
            active: device(0, 0, ""),
        };
        let mut cpu = adapter(1, 2, "blocked-cpu", true);
        cpu.shader_f16 = false;
        let source = FakeSource {
            adapter: Some(cpu),
            queries: std::cell::Cell::new(0),
        };
        let result = query_device_info_with_gpu_info(&source, &FakeBlocklist, "", &info);
        assert_eq!(
            result.gpu_blocked_reason,
            GpuBlockedReason::kBlocklistedForCpuAdapter
        );
        assert!(!result.supports_fp16);
    }

    #[test]
    fn failed_query_keeps_the_config_error() {
        let info = FakeGpuInfo {
            high_performance: Some(device(1, 2, "fine")),
            active: device(0, 0, ""),
        };
        let source = FakeSource {
            adapter: None,
            queries: std::cell::Cell::new(0),
        };
        let result = query_device_info_with_gpu_info(&source, &FakeBlocklist, "", &info);
        assert_eq!(result.gpu_blocked_reason, GpuBlockedReason::kGpuConfigError);
        assert_eq!(result.vendor_id, 1);
        assert_eq!(result.device_id, 2);
        assert_eq!(source.queries.get(), 1);
    }

    #[test]
    fn feature_override_reports_not_blocked_without_histogram() {
        let info = FakeGpuInfo {
            high_performance: Some(device(1, 2, "blocked")),
            active: device(0, 0, ""),
        };
        let source = FakeSource {
            adapter: None,
            queries: std::cell::Cell::new(0),
        };
        let mut features = FeatureList::default();
        features.set_enabled(&ALLOW_GPU_FOR_TESTING, true);
        let histograms = chromium_base::metrics::Histograms::default();
        let collector = FakeCollector { info };
        let result = query_device_info(
            &source,
            &collector,
            &FakeBlocklist,
            &features,
            &histograms,
            true,
        );
        assert_eq!(result.gpu_blocked_reason, GpuBlockedReason::kNotBlocked);
        assert!(result.supports_fp16);
        assert_eq!(source.queries.get(), 0);
        assert_eq!(histograms.total("OnDeviceModel.GpuBlockedReason"), 0);
    }

    struct FakeCollector {
        info: FakeGpuInfo,
    }

    impl GpuInfoCollector for FakeCollector {
        fn collect_basic_graphics_info(&self) -> Box<dyn GpuInfo> {
            Box::new(FakeGpuInfo {
                high_performance: self.info.high_performance.clone(),
                active: self.info.active.clone(),
            })
        }
    }
}
