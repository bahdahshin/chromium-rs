// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/system_cpu/host_processor_info_scanner.{h,cc}`.
//!
//! The C++ reads `host_processor_info` from macOS. That call is behind the
//! [`ProcessorInfoSource`] trait. The sequence check of the C++ is not
//! ported: the scanner is a plain value.

use components_offline_pages_s1::core_times::CoreTimes;

/// The load ticks of one processor, as `processor_cpu_load_info` has them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuLoadTicks {
    pub user: u32,
    pub nice: u32,
    pub system: u32,
    pub idle: u32,
}

/// The OS calls of the scanner.
pub trait ProcessorInfoSource {
    /// `base::mac::GetCPUType() == kTranslatedIntel`.
    fn is_translated_intel(&self) -> bool;
    /// `host_processor_info(PROCESSOR_CPU_LOAD_INFO)`: one entry per processor.
    /// `None` when the call fails.
    fn processor_cpu_loads(&self) -> Option<Vec<CpuLoadTicks>>;
}

/// Parses CPU time usage stats from the host processor info.
#[derive(Clone, Debug, Default)]
pub struct HostProcessorInfoScanner {
    core_times: Vec<CoreTimes>,
}

impl HostProcessorInfoScanner {
    /// `HostProcessorInfoScanner()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `core_times()`: the times of each processor, from the last `update`.
    pub fn core_times(&self) -> &[CoreTimes] {
        &self.core_times
    }

    /// `Update()`: reads the current times. Returns false, and keeps the old
    /// times, when the information is not available.
    pub fn update(&mut self, source: &dyn ProcessorInfoSource) -> bool {
        // Rosetta does not simulate the load information, so it is skipped.
        if source.is_translated_intel() {
            return false;
        }
        let Some(loads) = source.processor_cpu_loads() else {
            return false;
        };
        for (i, load) in loads.iter().enumerate() {
            if self.core_times.len() <= i {
                self.core_times.resize(i + 1, CoreTimes::default());
            }
            if let Some(core_time) = self.core_times.get_mut(i) {
                core_time.set_user(u64::from(load.user));
                core_time.set_nice(u64::from(load.nice));
                core_time.set_system(u64::from(load.system));
                core_time.set_idle(u64::from(load.idle));
            }
        }
        true
    }
}
