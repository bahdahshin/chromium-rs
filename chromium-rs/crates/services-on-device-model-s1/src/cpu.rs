// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/public/cpp/cpu.h` and `.cc`.
//!
//! The C++ reads the physical memory and processor count from `base::SysInfo`.
//! That is not in the tree, so the caller passes both values in.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use services_webnn_s1::on_device_model_features::{
    ON_DEVICE_MODEL_CPU_BACKEND, ON_DEVICE_MODEL_FORCE_CPU_BACKEND,
};

static RAM_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_CPU_BACKEND,
    name: "on_device_cpu_ram_threshold_mb",
    default: 15000,
};

static PROCESSOR_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_CPU_BACKEND,
    name: "on_device_cpu_processor_count_threshold",
    default: 4,
};

// 32-bit devices are not supported by default.
static REQUIRE_64_BIT_PROCESSOR: FeatureParam<bool> = FeatureParam {
    feature: &ON_DEVICE_MODEL_CPU_BACKEND,
    name: "on_device_cpu_require_64_bit_processor",
    default: true,
};

fn is_64_bit_processor() -> bool {
    cfg!(target_pointer_width = "64")
}

/// `on_device_model::IsCpuCapable()`. `total_physical_memory` is in bytes and
/// `number_of_processors` is the processor count, as `base::SysInfo` gives them.
pub fn is_cpu_capable(
    features: &FeatureList,
    total_physical_memory: u64,
    number_of_processors: i32,
) -> bool {
    let force: &Feature = &ON_DEVICE_MODEL_FORCE_CPU_BACKEND;
    if features.is_enabled(force) {
        return true;
    }
    let ram_threshold_mb = u64::try_from(RAM_THRESHOLD.get(features)).unwrap_or(0);
    // base::MiB(): a value from an i32 times 2^20 cannot overflow u64.
    let ram_threshold_bytes = ram_threshold_mb * (1024 * 1024);
    features.is_enabled(&ON_DEVICE_MODEL_CPU_BACKEND)
        && (is_64_bit_processor() || !REQUIRE_64_BIT_PROCESSOR.get(features))
        && total_physical_memory >= ram_threshold_bytes
        && number_of_processors >= PROCESSOR_THRESHOLD.get(features)
}
