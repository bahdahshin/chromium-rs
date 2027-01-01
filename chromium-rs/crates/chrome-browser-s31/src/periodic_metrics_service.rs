// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_mode/metrics/periodic_metrics_service.{h,cc}`.
//!
//! The service records the RAM and swap usage of the kiosk session at the start
//! and then every `K_PERIODIC_METRICS_INTERVAL`. The C++ `RepeatingTimer` is a
//! task of the `TaskQueue` that re-posts itself with `post_delayed`. The task
//! holds a `Weak` reference, so it does nothing after the service is dropped.
//!
//! The system information (`base::SysInfo`, `base::GetSystemMemoryInfo`) is a
//! trait, `SysInfoSource`. `ProcMeminfoSource` reads `/proc/meminfo` for it.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// `kKioskRamUsagePercentageHistogram`.
pub const K_KIOSK_RAM_USAGE_PERCENTAGE_HISTOGRAM: &str = "Kiosk.RamUsagePercentage";
/// `kKioskSwapUsagePercentageHistogram`.
pub const K_KIOSK_SWAP_USAGE_PERCENTAGE_HISTOGRAM: &str = "Kiosk.SwapUsagePercentage";

/// `kPeriodicMetricsInterval`: `base::Hours(1)`.
pub fn periodic_metrics_interval() -> TimeDelta {
    TimeDelta::from_hours(1)
}

/// The swap values of `base::SystemMemoryInfo`, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwapInfo {
    pub swap_free_bytes: i64,
    pub swap_total_bytes: i64,
}

/// The parts of `base::SysInfo` and `base::GetSystemMemoryInfo` that the service
/// reads.
pub trait SysInfoSource {
    /// `base::SysInfo::AmountOfAvailablePhysicalMemory().InBytes()`.
    fn available_physical_memory_bytes(&self) -> i64;
    /// `base::SysInfo::AmountOfTotalPhysicalMemory().InBytes()`.
    fn total_physical_memory_bytes(&self) -> i64;
    /// `base::GetSystemMemoryInfo`: `None` if the values cannot be read.
    fn system_memory_info(&self) -> Option<SwapInfo>;
}

/// Reads `/proc/meminfo`, which holds the values of the `SysInfo` calls on Linux.
pub struct ProcMeminfoSource;

impl ProcMeminfoSource {
    /// Returns the value in bytes of a `/proc/meminfo` key, such as `MemTotal`,
    /// or `None` if the key is missing or its value does not parse.
    fn read_bytes(contents: &str, key: &str) -> Option<i64> {
        for line in contents.lines() {
            let Some(rest) = line.strip_prefix(key) else {
                continue;
            };
            let Some(rest) = rest.strip_prefix(':') else {
                continue;
            };
            // The value is in kB, as in `MemTotal:  16000 kB`.
            let mut parts = rest.split_ascii_whitespace();
            let value: i64 = parts.next()?.parse().ok()?;
            let kib = match parts.next() {
                Some("kB") | None => value,
                Some(_) => return None,
            };
            return kib.checked_mul(1024);
        }
        None
    }

    fn meminfo() -> Option<String> {
        std::fs::read_to_string("/proc/meminfo").ok()
    }
}

impl SysInfoSource for ProcMeminfoSource {
    fn available_physical_memory_bytes(&self) -> i64 {
        Self::meminfo()
            .and_then(|text| Self::read_bytes(&text, "MemAvailable"))
            .unwrap_or(-1)
    }

    fn total_physical_memory_bytes(&self) -> i64 {
        Self::meminfo()
            .and_then(|text| Self::read_bytes(&text, "MemTotal"))
            .unwrap_or(0)
    }

    fn system_memory_info(&self) -> Option<SwapInfo> {
        let text = Self::meminfo()?;
        Some(SwapInfo {
            swap_free_bytes: Self::read_bytes(&text, "SwapFree")?,
            swap_total_bytes: Self::read_bytes(&text, "SwapTotal")?,
        })
    }
}

/// `ReportUsedPercentage`: records the used part of `total`, as a percentage.
/// Records 100 if the values are not sensible.
fn report_used_percentage(
    histograms: &Histograms,
    histogram_name: &str,
    available: i64,
    total: i64,
) {
    let percents = if total <= 0 || available < 0 || total < available {
        100
    } else {
        // `(total - available) * 100 / total`, computed without overflow.
        (total - available).saturating_mul(100) / total
    };
    histograms.record(histogram_name, percents);
}

/// `PeriodicMetricsService`: records the kiosk RAM and swap usage periodically.
pub struct PeriodicMetricsService {
    inner: Rc<Inner>,
}

/// The state that the timer task refers to through a `Weak`.
struct Inner {
    queue: Rc<TaskQueue>,
    source: Box<dyn SysInfoSource>,
    histograms: Histograms,
    interval: TimeDelta,
    timer_task: Cell<Option<TaskId>>,
}

impl PeriodicMetricsService {
    /// `PeriodicMetricsService()`, with the system information `source` and the
    /// histograms `histograms`. The task queue `queue` runs the timer.
    pub fn new(
        queue: Rc<TaskQueue>,
        source: Box<dyn SysInfoSource>,
        histograms: Histograms,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                queue,
                source,
                histograms,
                interval: periodic_metrics_interval(),
                timer_task: Cell::new(None),
            }),
        }
    }

    /// `StartRecordingPeriodicMetrics()`: records all periodic metrics now, and
    /// then every `K_PERIODIC_METRICS_INTERVAL`.
    pub fn start_recording_periodic_metrics(&self) {
        record_periodic_metrics(&self.inner);
        start_timer(&self.inner);
    }

    /// `RecordPeriodicMetrics()`: records the RAM and the swap usage.
    pub fn record_periodic_metrics(&self) {
        record_periodic_metrics(&self.inner);
    }
}

impl Drop for PeriodicMetricsService {
    fn drop(&mut self) {
        // The destructor of `RepeatingTimer` stops the timer.
        if let Some(id) = self.inner.timer_task.take() {
            self.inner.queue.cancel(id);
        }
    }
}

/// `RecordPeriodicMetrics()` on the shared state.
fn record_periodic_metrics(inner: &Inner) {
    record_ram_usage(inner);
    record_swap_usage(inner);
}

/// `RecordRamUsage() const`.
fn record_ram_usage(inner: &Inner) {
    let available_ram = inner.source.available_physical_memory_bytes();
    let total_ram = inner.source.total_physical_memory_bytes();
    report_used_percentage(
        &inner.histograms,
        K_KIOSK_RAM_USAGE_PERCENTAGE_HISTOGRAM,
        available_ram,
        total_ram,
    );
}

/// `RecordSwapUsage() const`.
fn record_swap_usage(inner: &Inner) {
    let Some(memory) = inner.source.system_memory_info() else {
        return;
    };
    // `ByteSize::InKiB()` divides by 1024.
    let swap_free = memory.swap_free_bytes / 1024;
    let swap_total = memory.swap_total_bytes / 1024;
    report_used_percentage(
        &inner.histograms,
        K_KIOSK_SWAP_USAGE_PERCENTAGE_HISTOGRAM,
        swap_free,
        swap_total,
    );
}

/// `RepeatingTimer::Start`: runs `RecordPeriodicMetrics` every interval. Starting
/// again replaces the pending run.
fn start_timer(inner: &Rc<Inner>) {
    if let Some(id) = inner.timer_task.take() {
        inner.queue.cancel(id);
    }
    schedule_next(inner);
}

/// Posts the next run of the timer. The run re-posts itself while the service
/// is alive.
fn schedule_next(inner: &Rc<Inner>) {
    let weak: Weak<Inner> = Rc::downgrade(inner);
    let id = inner.queue.post_delayed(inner.interval, move || {
        if let Some(inner) = weak.upgrade() {
            // The run is over, so its id is no longer pending.
            inner.timer_task.set(None);
            record_periodic_metrics(&inner);
            schedule_next(&inner);
        }
    });
    inner.timer_task.set(Some(id));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixed set of values, as for `SysInfo` in a test.
    struct FakeSysInfo {
        available: i64,
        total: i64,
        swap: Option<SwapInfo>,
    }

    impl SysInfoSource for FakeSysInfo {
        fn available_physical_memory_bytes(&self) -> i64 {
            self.available
        }

        fn total_physical_memory_bytes(&self) -> i64 {
            self.total
        }

        fn system_memory_info(&self) -> Option<SwapInfo> {
            self.swap
        }
    }

    fn fake() -> Box<dyn SysInfoSource> {
        Box::new(FakeSysInfo {
            available: 512 * 1024 * 1024,
            total: 1024 * 1024 * 1024,
            swap: Some(SwapInfo {
                swap_free_bytes: 3 * 1024 * 1024,
                swap_total_bytes: 4 * 1024 * 1024,
            }),
        })
    }

    /// The fixture of the C++ test: a mock-time task queue and a histogram tester.
    struct Fixture {
        queue: Rc<TaskQueue>,
        histograms: Histograms,
        service: PeriodicMetricsService,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = Rc::new(TaskQueue::default());
            let histograms = Histograms::default();
            let service = PeriodicMetricsService::new(queue.clone(), fake(), histograms.clone());
            Self {
                queue,
                histograms,
                service,
            }
        }
    }

    #[test]
    fn periodic_metrics() {
        let fixture = Fixture::new();
        let metrics = [
            K_KIOSK_RAM_USAGE_PERCENTAGE_HISTOGRAM,
            K_KIOSK_SWAP_USAGE_PERCENTAGE_HISTOGRAM,
        ];
        for metric in metrics {
            assert_eq!(fixture.histograms.total(metric), 0);
        }
        fixture.service.start_recording_periodic_metrics();
        // Periodic metrics are recorded right after `start_recording_periodic_metrics`.
        for metric in metrics {
            assert_eq!(fixture.histograms.total(metric), 1);
        }
        // The next time they are recorded only after the interval.
        fixture.queue.fast_forward_by(TimeDelta::from_minutes(30));
        for metric in metrics {
            assert_eq!(fixture.histograms.total(metric), 1);
        }
        fixture.queue.fast_forward_by(TimeDelta::from_minutes(30));
        for metric in metrics {
            assert_eq!(fixture.histograms.total(metric), 2);
        }
    }

    #[test]
    fn ram_usage_percentage() {
        let fixture = Fixture::new();
        fixture.service.record_periodic_metrics();
        // Half of the RAM is used, and a quarter of the swap is used.
        assert_eq!(
            fixture
                .histograms
                .samples(K_KIOSK_RAM_USAGE_PERCENTAGE_HISTOGRAM),
            vec![50]
        );
        assert_eq!(
            fixture
                .histograms
                .samples(K_KIOSK_SWAP_USAGE_PERCENTAGE_HISTOGRAM),
            vec![25]
        );
    }

    #[test]
    fn report_used_percentage_sane_values() {
        let histograms = Histograms::default();
        report_used_percentage(&histograms, "h", 25, 100);
        report_used_percentage(&histograms, "h", 0, 100);
        assert_eq!(histograms.samples("h"), vec![75, 100]);
    }

    #[test]
    fn report_used_percentage_invalid_values_record_100() {
        let histograms = Histograms::default();
        // A total of zero or less.
        report_used_percentage(&histograms, "h", 0, 0);
        report_used_percentage(&histograms, "h", 0, -5);
        // A negative available amount.
        report_used_percentage(&histograms, "h", -1, 100);
        // More available than total.
        report_used_percentage(&histograms, "h", 200, 100);
        assert_eq!(histograms.samples("h"), vec![100, 100, 100, 100]);
    }

    #[test]
    fn swap_missing_records_nothing() {
        let queue = Rc::new(TaskQueue::default());
        let histograms = Histograms::default();
        let source = FakeSysInfo {
            available: 1,
            total: 2,
            swap: None,
        };
        let service = PeriodicMetricsService::new(queue, Box::new(source), histograms.clone());
        service.record_periodic_metrics();
        assert_eq!(histograms.total(K_KIOSK_SWAP_USAGE_PERCENTAGE_HISTOGRAM), 0);
        assert_eq!(histograms.total(K_KIOSK_RAM_USAGE_PERCENTAGE_HISTOGRAM), 1);
    }

    #[test]
    fn dropped_service_stops_the_timer() {
        let queue = Rc::new(TaskQueue::default());
        let histograms = Histograms::default();
        {
            let service = PeriodicMetricsService::new(queue.clone(), fake(), histograms.clone());
            service.start_recording_periodic_metrics();
        }
        queue.fast_forward_by(TimeDelta::from_hours(3));
        assert_eq!(histograms.total(K_KIOSK_RAM_USAGE_PERCENTAGE_HISTOGRAM), 1);
    }

    #[test]
    fn proc_meminfo_parsing() {
        let text = "MemTotal:       1000 kB\nMemAvailable:    500 kB\nSwapTotal:  0 kB\n";
        assert_eq!(
            ProcMeminfoSource::read_bytes(text, "MemTotal"),
            Some(1000 * 1024)
        );
        assert_eq!(
            ProcMeminfoSource::read_bytes(text, "MemAvailable"),
            Some(500 * 1024)
        );
        assert_eq!(ProcMeminfoSource::read_bytes(text, "SwapTotal"), Some(0));
        assert_eq!(ProcMeminfoSource::read_bytes(text, "SwapFree"), None);
        assert_eq!(
            ProcMeminfoSource::read_bytes("MemTotal: x kB\n", "MemTotal"),
            None
        );
        assert_eq!(
            ProcMeminfoSource::read_bytes("MemTotal: 5 MB\n", "MemTotal"),
            None
        );
    }
}
