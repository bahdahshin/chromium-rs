// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/performance_class.{h,cc}`.
//!
//! `ChromeML` is a class in `chrome_ml.h`, which is not ported in this crate.
//! Its one method used here is the trait [`ChromeML`]. The feature parameters
//! are read from the `FeatureList` and the UMA histograms are recorded in the
//! [`Histograms`] that the caller passes. The C++ reads both globally.

use std::time::Instant;

use chromium_base::feature::{FeatureList, FeatureParam};
use chromium_base::metrics::Histograms;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model as mojom;
use services_device_s1::chrome_ml_api::ChromeMLPerformanceInfo;
use services_webnn_s1::on_device_model_features::ON_DEVICE_MODEL_PERFORMANCE_PARAMS;

const BYTES_PER_MB: u64 = 1024 * 1024;

// The threshold for GPU RAM below which the device is considered VeryLow.
static LOW_RAM_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_PERFORMANCE_PARAMS,
    name: "on_device_low_ram_threshold_mb",
    default: 3000,
};

// RAM threshold necessary to be considered High or better.
static HIGH_RAM_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_PERFORMANCE_PARAMS,
    name: "on_device_high_ram_threshold_mb",
    default: 5500,
};

// Output threshold to be considered Low or better.
static LOW_OUTPUT_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_PERFORMANCE_PARAMS,
    name: "on_device_low_output_threshold",
    default: 5,
};

// Input speed min thresholds or each device class.
static LOW_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_PERFORMANCE_PARAMS,
    name: "on_device_low_threshold",
    default: 50,
};

static MEDIUM_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_PERFORMANCE_PARAMS,
    name: "on_device_medium_threshold",
    default: 75,
};

static HIGH_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_PERFORMANCE_PARAMS,
    name: "on_device_high_threshold",
    default: 200,
};

static VERY_HIGH_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_PERFORMANCE_PARAMS,
    name: "on_device_very_high_threshold",
    default: 500,
};

/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VeryLowPerformanceReason {
    LowRam = 0,
    SlowOutput = 1,
    SlowInput = 2,
}

fn log_very_low_reason(histograms: &Histograms, reason: VeryLowPerformanceReason) {
    histograms.record("OnDeviceModel.BenchmarkVeryLowReason", reason as i64);
}

/// The fields of `ml::DeviceInfo` (`gpu_blocklist.h`) that this file reads.
/// The GPU blocked reason uses the mojom enum, which has the same values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub vendor_id: i32,
    pub device_id: i32,
    pub driver_version: String,
    pub supports_fp16: bool,
    pub gpu_blocked_reason: mojom::GpuBlockedReason,
}

/// The part of `ChromeML` that this file uses: `GetEstimatedPerformance`.
pub trait ChromeML {
    /// Fills `info` and returns whether the benchmark succeeded.
    fn get_estimated_performance(&self, info: &mut ChromeMLPerformanceInfo) -> bool;
}

/// Returns the low threshold of VRAM in MiB. All devices with VRAM under this
/// value are considered `kVeryLow` as their `PerformanceClass`.
pub fn get_low_ram_threshold_mb(features: &FeatureList) -> u64 {
    // static_cast<uint64_t>(int): the same sign extension as C++.
    LOW_RAM_THRESHOLD.get(features) as u64
}

/// Returns the high threshold of VRAM in MiB. Only devices with VRAM higher than
/// this value may be considered `kHigh` or better as their `PerformanceClass`.
pub fn get_high_ram_threshold_mb(features: &FeatureList) -> u64 {
    HIGH_RAM_THRESHOLD.get(features) as u64
}

/// Returns the device info and performance info as a pair.
///
/// `system_ram_bytes` is `base::SysInfo::AmountOfTotalPhysicalMemory()`.
pub fn get_device_and_performance_info(
    chrome_ml: &dyn ChromeML,
    query_device_info: &DeviceInfo,
    features: &FeatureList,
    histograms: &Histograms,
    system_ram_bytes: u64,
) -> (mojom::DevicePerformanceInfo, mojom::DeviceInfo) {
    let mut device_info = mojom::DeviceInfo {
        vendor_id: query_device_info.vendor_id,
        device_id: query_device_info.device_id,
        driver_version: query_device_info.driver_version.clone(),
        supports_fp16: query_device_info.supports_fp16,
        gpu_blocked_reason: None,
    };

    if query_device_info.gpu_blocked_reason != mojom::GpuBlockedReason::kNotBlocked {
        device_info.gpu_blocked_reason = Some(query_device_info.gpu_blocked_reason);
        let perf_info = mojom::DevicePerformanceInfo {
            performance_class: mojom::PerformanceClass::kGpuBlocked,
            vram_mb: 0,
        };
        return (perf_info, device_info);
    }

    let mut info = ChromeMLPerformanceInfo::default();
    let benchmark_timer = Instant::now();
    let success = chrome_ml.get_estimated_performance(&mut info);
    let elapsed_ms = i64::try_from(benchmark_timer.elapsed().as_millis()).unwrap_or(i64::MAX);
    histograms.record("OnDeviceModel.BenchmarkDuration2", elapsed_ms);
    histograms.record("OnDeviceModel.BenchmarkSuccess", i64::from(success));

    if !success {
        let perf_info = mojom::DevicePerformanceInfo {
            performance_class: mojom::PerformanceClass::kError,
            vram_mb: 0,
        };
        return (perf_info, device_info);
    }

    let mut perf_info = mojom::DevicePerformanceInfo {
        performance_class: mojom::PerformanceClass::kError,
        vram_mb: 0,
    };
    let input_speed = info.input_speed;
    let output_speed = info.output_speed;
    let is_integrated_gpu = info.is_integrated_gpu;
    // `int system_ram` in MiB.
    let system_ram = system_ram_bytes / BYTES_PER_MB;
    let gpu_kind = if is_integrated_gpu {
        "Integrated"
    } else {
        "Discrete"
    };
    histograms.record(
        &format!("OnDeviceModel.SystemRAM.{gpu_kind}"),
        i64::try_from(system_ram).unwrap_or(i64::MAX),
    );
    let mut device_heap_mb = info.device_heap_size / BYTES_PER_MB;
    histograms.record(
        &format!("OnDeviceModel.DeviceHeapSize.{gpu_kind}"),
        i64::try_from(device_heap_mb).unwrap_or(i64::MAX),
    );
    // Float samples are truncated to int, as the C++ implicit conversion does.
    histograms.record(
        "OnDeviceModel.BenchmarkEstimatedTokensPerSecond.Input",
        input_speed as i64,
    );
    histograms.record(
        "OnDeviceModel.BenchmarkEstimatedTokensPerSecond.Output",
        output_speed as i64,
    );

    // Integrated GPUs can use at least 1/2 of system RAM as VRAM. Mac doesn't
    // allow directly querying VRAM, and instead returns the "recommended" maximum
    // VRAM to use, which may change depending on system load. This ensures that
    // for integrated GPUs we have a more reasonable value in that case.
    if is_integrated_gpu {
        device_heap_mb = device_heap_mb.max(system_ram / 2);
    }

    perf_info.vram_mb = device_heap_mb;
    // The float thresholds are read as ints and converted to float, as in C++.
    if device_heap_mb < get_low_ram_threshold_mb(features) {
        log_very_low_reason(histograms, VeryLowPerformanceReason::LowRam);
        perf_info.performance_class = mojom::PerformanceClass::kVeryLow;
        return (perf_info, device_info);
    }

    if output_speed < LOW_OUTPUT_THRESHOLD.get(features) as f32 {
        log_very_low_reason(histograms, VeryLowPerformanceReason::SlowOutput);
        perf_info.performance_class = mojom::PerformanceClass::kVeryLow;
        return (perf_info, device_info);
    }

    if input_speed < LOW_THRESHOLD.get(features) as f32 {
        log_very_low_reason(histograms, VeryLowPerformanceReason::SlowInput);
        perf_info.performance_class = mojom::PerformanceClass::kVeryLow;
    } else if input_speed < MEDIUM_THRESHOLD.get(features) as f32 {
        perf_info.performance_class = mojom::PerformanceClass::kLow;
    } else if input_speed < HIGH_THRESHOLD.get(features) as f32
        || device_heap_mb < get_high_ram_threshold_mb(features)
    {
        perf_info.performance_class = mojom::PerformanceClass::kMedium;
    } else if input_speed < VERY_HIGH_THRESHOLD.get(features) as f32 {
        perf_info.performance_class = mojom::PerformanceClass::kHigh;
    } else {
        perf_info.performance_class = mojom::PerformanceClass::kVeryHigh;
    }

    (perf_info, device_info)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeChromeMl {
        success: bool,
        info: ChromeMLPerformanceInfo,
    }

    impl ChromeML for FakeChromeMl {
        fn get_estimated_performance(&self, info: &mut ChromeMLPerformanceInfo) -> bool {
            *info = self.info;
            self.success
        }
    }

    fn device() -> DeviceInfo {
        DeviceInfo {
            vendor_id: 0x10de,
            device_id: 0x2204,
            driver_version: "1.0".to_string(),
            supports_fp16: true,
            gpu_blocked_reason: mojom::GpuBlockedReason::kNotBlocked,
        }
    }

    fn info(input: f32, output: f32, integrated: bool, heap_mb: u64) -> ChromeMLPerformanceInfo {
        ChromeMLPerformanceInfo {
            input_speed: input,
            output_speed: output,
            is_integrated_gpu: integrated,
            device_heap_size: heap_mb * BYTES_PER_MB,
            max_buffer_size: 0,
        }
    }

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn thresholds_use_defaults() {
        let features = FeatureList::default();
        assert_eq!(get_low_ram_threshold_mb(&features), 3000);
        assert_eq!(get_high_ram_threshold_mb(&features), 5500);
    }

    #[test]
    fn gpu_blocked_skips_benchmark() {
        let histograms = Histograms::default();
        let chrome_ml = FakeChromeMl {
            success: true,
            info: info(300.0, 10.0, false, 8000),
        };
        let mut query = device();
        query.gpu_blocked_reason = mojom::GpuBlockedReason::kBlocklisted;
        let (perf, device_info) = get_device_and_performance_info(
            &chrome_ml,
            &query,
            &FeatureList::default(),
            &histograms,
            16 * GIB,
        );
        assert_eq!(perf.performance_class, mojom::PerformanceClass::kGpuBlocked);
        assert_eq!(perf.vram_mb, 0);
        assert_eq!(
            device_info.gpu_blocked_reason,
            Some(mojom::GpuBlockedReason::kBlocklisted)
        );
        assert_eq!(histograms.total("OnDeviceModel.BenchmarkSuccess"), 0);
    }

    #[test]
    fn failed_benchmark_is_error() {
        let histograms = Histograms::default();
        let chrome_ml = FakeChromeMl {
            success: false,
            info: ChromeMLPerformanceInfo::default(),
        };
        let (perf, _) = get_device_and_performance_info(
            &chrome_ml,
            &device(),
            &FeatureList::default(),
            &histograms,
            16 * GIB,
        );
        assert_eq!(perf.performance_class, mojom::PerformanceClass::kError);
        assert_eq!(
            histograms.samples("OnDeviceModel.BenchmarkSuccess"),
            vec![0]
        );
    }

    #[test]
    fn low_ram_is_very_low() {
        let histograms = Histograms::default();
        let chrome_ml = FakeChromeMl {
            success: true,
            info: info(300.0, 10.0, false, 2000),
        };
        let (perf, _) = get_device_and_performance_info(
            &chrome_ml,
            &device(),
            &FeatureList::default(),
            &histograms,
            16 * GIB,
        );
        assert_eq!(perf.performance_class, mojom::PerformanceClass::kVeryLow);
        assert_eq!(perf.vram_mb, 2000);
        assert_eq!(
            histograms.samples("OnDeviceModel.BenchmarkVeryLowReason"),
            vec![0]
        );
        assert_eq!(
            histograms.samples("OnDeviceModel.DeviceHeapSize.Discrete"),
            vec![2000]
        );
    }

    #[test]
    fn medium_for_mid_speed() {
        let histograms = Histograms::default();
        let chrome_ml = FakeChromeMl {
            success: true,
            info: info(100.0, 10.0, false, 8000),
        };
        let (perf, _) = get_device_and_performance_info(
            &chrome_ml,
            &device(),
            &FeatureList::default(),
            &histograms,
            16 * GIB,
        );
        assert_eq!(perf.performance_class, mojom::PerformanceClass::kMedium);
        assert_eq!(perf.vram_mb, 8000);
    }

    #[test]
    fn integrated_gpu_uses_half_of_system_ram() {
        let histograms = Histograms::default();
        let chrome_ml = FakeChromeMl {
            success: true,
            info: info(300.0, 10.0, true, 100),
        };
        let (perf, _) = get_device_and_performance_info(
            &chrome_ml,
            &device(),
            &FeatureList::default(),
            &histograms,
            16 * GIB,
        );
        assert_eq!(perf.vram_mb, 8192);
        assert_eq!(perf.performance_class, mojom::PerformanceClass::kHigh);
        assert_eq!(
            histograms.samples("OnDeviceModel.SystemRAM.Integrated"),
            vec![16384]
        );
    }
}
