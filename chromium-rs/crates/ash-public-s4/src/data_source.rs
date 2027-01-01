// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The source of the data that draws the HUD display, from
//! `ash/hud_display/data_source.h` and `data_source.cc`.

use ash_constants_s3::memory_status::{MemoryStatus, MemoryStatusSource};

use crate::cpu_stats::{get_proc_stat_cpu, CpuStats};

/// One reading of the memory and CPU figures. All memory sizes are in bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot {
    /// The lowest free RAM seen. Starts at the largest value, as in C++.
    pub free_ram: i64,
    /// Amount of physical RAM installed.
    pub physical_ram: i64,
    /// As reported in `/proc/meminfo`.
    pub total_ram: i64,
    /// Amount of RSS Private memory used by the "/android" cgroup.
    pub arc_rss: i64,
    /// Amount of RSS Shared memory used by the "/android" cgroup.
    pub arc_rss_shared: i64,
    /// Amount of RSS Private memory used by the Chrome browser process.
    pub browser_rss: i64,
    /// Amount of RSS Shared memory used by the Chrome browser process.
    pub browser_rss_shared: i64,
    /// Amount of GPU memory used by the kernel GPU driver.
    pub gpu_kernel: i64,
    /// Amount of RSS Private memory used by the Chrome GPU process.
    pub gpu_rss: i64,
    /// Amount of RSS Shared memory used by the Chrome GPU process.
    pub gpu_rss_shared: i64,
    /// Amount of RSS Private memory used by Chrome renderer processes.
    pub renderers_rss: i64,
    /// Amount of RSS Shared memory used by Chrome renderer processes.
    pub renderers_rss_shared: i64,
    /// CPU stats are calculated only in `get_snapshot_and_reset`. The CPU
    /// parts sum to 1.
    pub cpu_idle_part: f32,
    /// Amount spent in user and nice mode.
    pub cpu_user_part: f32,
    /// Amount spent in system mode.
    pub cpu_system_part: f32,
    /// Other states: irq, etc.
    pub cpu_other_part: f32,
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot {
            free_ram: i64::MAX,
            physical_ram: 0,
            total_ram: 0,
            arc_rss: 0,
            arc_rss_shared: 0,
            browser_rss: 0,
            browser_rss_shared: 0,
            gpu_kernel: 0,
            gpu_rss: 0,
            gpu_rss_shared: 0,
            renderers_rss: 0,
            renderers_rss_shared: 0,
            cpu_idle_part: 0.0,
            cpu_user_part: 0.0,
            cpu_system_part: 0.0,
            cpu_other_part: 0.0,
        }
    }
}

/// The source of the data to draw the HUD display. It must be used where
/// blocking I/O is allowed, because it reads `/proc`.
pub struct DataSource {
    /// The memory source that `MemoryStatus` reads. The C++ reads the system
    /// directly, so the caller supplies it here.
    memory_source: Box<dyn MemoryStatusSource>,
    /// The current system snapshot.
    snapshot: Snapshot,
    /// The last CPU stats snapshot.
    cpu_stats_latest: CpuStats,
    /// The last stats before the counters were reset, to calculate the delta.
    cpu_stats_base: CpuStats,
}

/// `EstimatePhysicalRAMSize`: the number of bytes, rounded up to the next
/// gigabyte.
fn estimate_physical_ram_size(total_ram: i64) -> i64 {
    // Round up to nearest Gigabyte.
    const ONE_GIG: i64 = 1024 * 1024 * 1024;
    if total_ram % ONE_GIG != 0 {
        (total_ram / ONE_GIG)
            .saturating_add(1)
            .saturating_mul(ONE_GIG)
    } else {
        total_ram
    }
}

/// `Delta`: the difference of two counter sets, where a counter that went past
/// its maximum and started again from zero is handled.
fn delta(newer: &CpuStats, older: &CpuStats) -> CpuStats {
    // Calculates (left - right) assuming `left` and `right` are increasing
    // unsigned counters with respect to possible counter overflow.
    let minus = |left: u64, right: u64| {
        if left > right {
            left - right
        } else {
            left + (u64::MAX - right)
        }
    };
    CpuStats {
        user: minus(newer.user, older.user),
        nice: minus(newer.nice, older.nice),
        system: minus(newer.system, older.system),
        idle: minus(newer.idle, older.idle),
        iowait: minus(newer.iowait, older.iowait),
        irq: minus(newer.irq, older.irq),
        softirq: minus(newer.softirq, older.softirq),
        steal: minus(newer.steal, older.steal),
        guest: minus(newer.guest, older.guest),
        guest_nice: minus(newer.guest_nice, older.guest_nice),
    }
}

/// `Sum`: the sum of all entries, which wraps on overflow as the unsigned C++
/// sum does.
fn sum(stats: &CpuStats) -> u64 {
    [
        stats.user,
        stats.nice,
        stats.system,
        stats.idle,
        stats.iowait,
        stats.irq,
        stats.softirq,
        stats.steal,
        stats.guest,
        stats.guest_nice,
    ]
    .iter()
    .fold(0u64, |total, value| total.wrapping_add(*value))
}

impl DataSource {
    /// The constructor. `memory_source` is what the memory figures are read from.
    pub fn new(memory_source: Box<dyn MemoryStatusSource>) -> Self {
        DataSource {
            memory_source,
            snapshot: Snapshot::default(),
            cpu_stats_latest: CpuStats::default(),
            cpu_stats_base: CpuStats::default(),
        }
    }

    /// Refreshes the data, returns the snapshot, and starts the next interval.
    ///
    /// # Panics
    ///
    /// Panics when `/proc/stat` cannot be parsed, as the C++ `CHECK`s do.
    pub fn get_snapshot_and_reset(&mut self) -> Snapshot {
        // Refresh data synchronously.
        self.refresh();
        let mut snapshot = self.get_snapshot();
        if self.cpu_stats_base.user > 0 {
            // Calculate CPU graph values for the last interval.
            let cpu_stats_delta = delta(&self.cpu_stats_latest, &self.cpu_stats_base);
            let cpu_ticks_total = sum(&cpu_stats_delta) as f64;

            snapshot.cpu_idle_part = (cpu_stats_delta.idle as f64 / cpu_ticks_total) as f32;
            snapshot.cpu_user_part = (cpu_stats_delta.user.wrapping_add(cpu_stats_delta.nice)
                as f64
                / cpu_ticks_total) as f32;
            snapshot.cpu_system_part = (cpu_stats_delta.system as f64 / cpu_ticks_total) as f32;
            // The remaining part is "other". It is clamped to 0 to 1, as the
            // C++ `to_0_1` does.
            let other =
                1.0f32 - snapshot.cpu_idle_part - snapshot.cpu_user_part - snapshot.cpu_system_part;
            snapshot.cpu_other_part = other.clamp(0.0, 1.0);
        }

        self.reset_counters();
        snapshot
    }

    fn get_snapshot(&self) -> Snapshot {
        self.snapshot
    }

    fn reset_counters(&mut self) {
        self.snapshot = Snapshot::default();
        self.cpu_stats_base = self.cpu_stats_latest;
        self.cpu_stats_latest = CpuStats::default();
    }

    /// Reads the memory and CPU figures, and keeps the largest memory values.
    fn refresh(&mut self) {
        let memory_status = MemoryStatus::new(self.memory_source.as_ref());
        let snapshot = &mut self.snapshot;
        snapshot.physical_ram = snapshot
            .physical_ram
            .max(estimate_physical_ram_size(memory_status.total_ram_size()));
        snapshot.total_ram = snapshot.total_ram.max(memory_status.total_ram_size());
        snapshot.free_ram = snapshot.free_ram.min(memory_status.total_free());
        snapshot.arc_rss = snapshot.arc_rss.max(memory_status.arc_rss());
        snapshot.arc_rss_shared = snapshot.arc_rss_shared.max(memory_status.arc_rss_shared());
        snapshot.browser_rss = snapshot.browser_rss.max(memory_status.browser_rss());
        snapshot.browser_rss_shared = snapshot
            .browser_rss_shared
            .max(memory_status.browser_rss_shared());
        snapshot.renderers_rss = snapshot.renderers_rss.max(memory_status.renderers_rss());
        snapshot.renderers_rss_shared = snapshot
            .renderers_rss_shared
            .max(memory_status.renderers_rss_shared());
        snapshot.gpu_rss_shared = snapshot.gpu_rss_shared.max(memory_status.gpu_rss_shared());
        snapshot.gpu_rss = snapshot.gpu_rss.max(memory_status.gpu_rss());
        snapshot.gpu_kernel = snapshot.gpu_kernel.max(memory_status.gpu_kernel());
        self.cpu_stats_latest = get_proc_stat_cpu();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_ram_rounds_up_to_a_gigabyte() {
        const GIG: i64 = 1024 * 1024 * 1024;
        assert_eq!(estimate_physical_ram_size(0), 0);
        assert_eq!(estimate_physical_ram_size(GIG), GIG);
        assert_eq!(estimate_physical_ram_size(GIG + 1), 2 * GIG);
        assert_eq!(estimate_physical_ram_size(3 * GIG - 5), 3 * GIG);
    }

    #[test]
    fn delta_handles_counter_overflow() {
        let older = CpuStats {
            user: 10,
            idle: u64::MAX - 5,
            ..CpuStats::default()
        };
        let newer = CpuStats {
            user: 25,
            idle: 3,
            ..CpuStats::default()
        };
        let result = delta(&newer, &older);
        assert_eq!(result.user, 15);
        // The idle counter wrapped: 3 + (MAX - (MAX - 5)) is 8.
        assert_eq!(result.idle, 8);
    }

    #[test]
    fn sum_wraps_like_unsigned_addition() {
        let stats = CpuStats {
            user: u64::MAX,
            nice: 2,
            ..CpuStats::default()
        };
        assert_eq!(sum(&stats), 1);
    }

    #[test]
    fn default_snapshot_has_the_largest_free_ram() {
        let snapshot = Snapshot::default();
        assert_eq!(snapshot.free_ram, i64::MAX);
        assert_eq!(snapshot.total_ram, 0);
        assert_eq!(snapshot.cpu_other_part, 0.0);
    }
}
