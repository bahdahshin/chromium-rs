// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/cpu_metrics_provider.{h,cc}`.
//!
//! `base::CPU` and `base::SysInfo` are not in any crate, so they are traits
//! here. The C++ constructs `base::CPU` in each call; the caller supplies the
//! values instead.

use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto;
use components_metrics_s1::metrics_provider::MetricsProvider;
use components_metrics_s4::early_safe_metrics_provider::EarlySafeMetricsProvider;

/// The part of `base::CPU` that the provider reads.
pub trait CpuInfo {
    /// `vendor_name()`.
    fn vendor_name(&self) -> String;
    /// `signature()`: the raw CPUID signature, as a C `int`.
    fn signature(&self) -> i32;
    /// `is_running_in_vm()`.
    fn is_running_in_vm(&self) -> bool;
}

/// The part of `base::SysInfo` that the provider reads.
pub trait SysInfo {
    /// `SysInfo::NumberOfProcessors()`.
    fn number_of_processors(&self) -> i32;
    /// `SysInfo::NumberOfEfficientProcessors()`.
    fn number_of_efficient_processors(&self) -> i32;
}

/// `metrics::CPUMetricsProvider`: adds CPU information to the system profile.
/// It does not provide CPU usage.
pub struct CPUMetricsProvider {
    emitted: bool,
    cpu: Box<dyn CpuInfo>,
    sys_info: Box<dyn SysInfo>,
}

impl CPUMetricsProvider {
    /// Creates the provider that reads the CPU and system information from
    /// `cpu` and `sys_info`.
    pub fn new(cpu: Box<dyn CpuInfo>, sys_info: Box<dyn SysInfo>) -> Self {
        Self {
            emitted: false,
            cpu,
            sys_info,
        }
    }
}

impl MetricsProvider for CPUMetricsProvider {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    /// `ProvideSystemProfileMetrics`: fills `hardware.cpu`.
    fn provide_system_profile_metrics(&mut self, system_profile: &mut SystemProfileProto) {
        let cpu = system_profile
            .hardware
            .get_or_insert_with(Default::default)
            .cpu
            .get_or_insert_with(Default::default);
        cpu.vendor_name = Some(self.cpu.vendor_name());
        // The proto stores a uint32, so the C++ int is converted with the same
        // bit pattern.
        cpu.signature = Some(self.cpu.signature() as u32);
        cpu.num_cores = Some(self.sys_info.number_of_processors() as u32);
        cpu.num_efficient_cores = Some(self.sys_info.number_of_efficient_processors() as u32);
        cpu.is_hypervisor = Some(self.cpu.is_running_in_vm());
    }
}

impl EarlySafeMetricsProvider for CPUMetricsProvider {}
