// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/config/device_perf_info.h` and `gpu/config/device_perf_info.cc`.
//!
//! The C++ keeps one process-wide `DevicePerfInfo` behind a lock. Here the
//! value is a `static Mutex`. A poisoned lock is read anyway, which matches
//! `base::AutoLock`, which has no poisoning.
//!
//! The Windows fields (`system_commit_limit_mb`, `d3d11_feature_level` and
//! `has_discrete_gpu`) are not here: they exist only when `BUILDFLAG(IS_WIN)`.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// `gpu::IntelGpuGeneration`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum IntelGpuGeneration {
    #[default]
    NonIntel = 0,
    /// Intel GPU, but not one of the following generations.
    UnknownIntel = 1,
    Gen4 = 4,
    Gen5 = 5,
    Gen6 = 6,
    Gen7 = 7,
    Gen8 = 8,
    Gen9 = 9,
    Gen10 = 10,
    Gen11 = 11,
    Xe = 12,
    Xe2 = 13,
    Xe3 = 14,
}

impl IntelGpuGeneration {
    /// `kMaxValue`.
    pub const MAX_VALUE: IntelGpuGeneration = IntelGpuGeneration::Xe3;
}

/// `gpu::HasDiscreteGpu`. Only the Windows code reads it, but the enum is not
/// in a Windows-only block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum HasDiscreteGpu {
    No = 0,
    Yes = 1,
    #[default]
    Unknown = 2,
}

impl HasDiscreteGpu {
    /// `kMaxValue`.
    pub const MAX_VALUE: HasDiscreteGpu = HasDiscreteGpu::Unknown;
}

/// `gpu::DevicePerfInfo`, without the Windows fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DevicePerfInfo {
    pub total_physical_memory_mb: u32,
    pub total_disk_space_mb: u32,
    pub hardware_concurrency: u32,
    /// Filled in on the browser side only.
    pub intel_gpu_generation: IntelGpuGeneration,
    /// Filled in on the browser side only.
    pub software_rendering: bool,
}

/// `g_device_perf_info`.
static DEVICE_PERF_INFO: Mutex<Option<DevicePerfInfo>> = Mutex::new(None);

/// `GetLock()`: the lock that guards `g_device_perf_info`.
fn lock_device_perf_info() -> MutexGuard<'static, Option<DevicePerfInfo>> {
    DEVICE_PERF_INFO
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// `gpu::GetDevicePerfInfo()`. `None` until `set_device_perf_info` is called.
pub fn get_device_perf_info() -> Option<DevicePerfInfo> {
    *lock_device_perf_info()
}

/// `gpu::SetDevicePerfInfo()`.
pub fn set_device_perf_info(device_perf_info: &DevicePerfInfo) {
    *lock_device_perf_info() = Some(*device_perf_info);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_initializers() {
        let info = DevicePerfInfo::default();
        assert_eq!(info.total_physical_memory_mb, 0);
        assert_eq!(info.total_disk_space_mb, 0);
        assert_eq!(info.hardware_concurrency, 0);
        assert_eq!(info.intel_gpu_generation, IntelGpuGeneration::NonIntel);
        assert!(!info.software_rendering);
        assert_eq!(HasDiscreteGpu::default(), HasDiscreteGpu::Unknown);
    }

    #[test]
    fn enum_values_and_max_values() {
        assert_eq!(IntelGpuGeneration::UnknownIntel as i32, 1);
        assert_eq!(IntelGpuGeneration::Gen4 as i32, 4);
        assert_eq!(IntelGpuGeneration::Xe3 as i32, 14);
        assert_eq!(IntelGpuGeneration::MAX_VALUE, IntelGpuGeneration::Xe3);
        assert_eq!(HasDiscreteGpu::No as i32, 0);
        assert_eq!(HasDiscreteGpu::Yes as i32, 1);
        assert_eq!(HasDiscreteGpu::MAX_VALUE as i32, 2);
    }

    #[test]
    fn set_then_get_returns_the_stored_value() {
        let info = DevicePerfInfo {
            total_physical_memory_mb: 8192,
            total_disk_space_mb: 512_000,
            hardware_concurrency: 8,
            intel_gpu_generation: IntelGpuGeneration::Gen11,
            software_rendering: true,
        };
        set_device_perf_info(&info);
        assert_eq!(get_device_perf_info(), Some(info));
    }
}
