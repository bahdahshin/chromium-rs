// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/resource_coordinator/public/cpp/memory_instrumentation/global_memory_dump.{h,cc}.
//!
//! The C++ `std::forward_list` of process dumps keeps the order in which the
//! mojom message gave them, and so does the `Vec` here. The C++ `unique_ptr`
//! of the mojom structs is an `Option`: a null `GlobalMemoryDumpPtr` gives
//! `None`.

use chromium_mojom::mojo::public::mojom::base::process_id::ProcessId;
use chromium_mojom::services::resource_coordinator::public::mojom::memory_instrumentation::memory_instrumentation as wire;

/// `GlobalMemoryDump::ProcessDump`: one process of a global dump.
#[derive(Clone, Debug)]
pub struct ProcessDump {
    raw_dump: wire::ProcessMemoryDump,
}

impl ProcessDump {
    /// `ProcessDump(process_memory_dump)`.
    pub fn new(process_memory_dump: wire::ProcessMemoryDump) -> ProcessDump {
        ProcessDump {
            raw_dump: process_memory_dump,
        }
    }

    /// `GetMetric(dump_name, metric_name)`: the numeric entry `metric_name` of
    /// the dump `dump_name`, or `None` if either is missing.
    pub fn get_metric(&self, dump_name: &str, metric_name: &str) -> Option<u64> {
        let dump = self.raw_dump.chrome_allocator_dumps.get(dump_name)?;
        dump.numeric_entries.get(metric_name).copied()
    }

    /// `pid()`.
    pub fn pid(&self) -> ProcessId {
        self.raw_dump.pid.clone()
    }

    /// `process_type()`.
    pub fn process_type(&self) -> wire::ProcessType {
        self.raw_dump.process_type
    }

    /// `service_name()`.
    pub fn service_name(&self) -> &Option<String> {
        &self.raw_dump.service_name
    }

    /// `os_dump()`.
    pub fn os_dump(&self) -> &wire::OSMemDump {
        &self.raw_dump.os_dump
    }
}

/// `GlobalMemoryDump::AggregatedMetrics`.
#[derive(Clone, Debug)]
pub struct AggregatedMetrics {
    aggregated_metrics: wire::AggregatedMetrics,
}

impl AggregatedMetrics {
    /// `kInvalid`.
    pub const INVALID: i32 = -1;

    /// `AggregatedMetrics(aggregated_metrics)`. A null pointer gives the
    /// default metrics.
    pub fn new(aggregated_metrics: Option<wire::AggregatedMetrics>) -> AggregatedMetrics {
        AggregatedMetrics {
            aggregated_metrics: aggregated_metrics.unwrap_or_default(),
        }
    }

    /// `native_library_resident_kb()`.
    pub fn native_library_resident_kb(&self) -> i32 {
        self.aggregated_metrics.native_library_resident_kb
    }

    /// `native_library_resident_not_ordered_kb()`.
    pub fn native_library_resident_not_ordered_kb(&self) -> i32 {
        self.aggregated_metrics
            .native_library_resident_not_ordered_kb
    }
}

/// `GlobalMemoryDump`: the dumps of all processes, as returned to consumers
/// of the memory instrumentation service.
#[derive(Clone, Debug)]
pub struct GlobalMemoryDump {
    process_dumps: Vec<ProcessDump>,
    aggregated_metrics: AggregatedMetrics,
}

impl GlobalMemoryDump {
    /// `GlobalMemoryDump(process_dumps, aggregated_metrics)`. The process dumps
    /// keep their order.
    fn new(
        process_dumps: Vec<wire::ProcessMemoryDump>,
        aggregated_metrics: Option<wire::AggregatedMetrics>,
    ) -> GlobalMemoryDump {
        GlobalMemoryDump {
            process_dumps: process_dumps.into_iter().map(ProcessDump::new).collect(),
            aggregated_metrics: AggregatedMetrics::new(aggregated_metrics),
        }
    }

    /// `MoveFrom(ptr)`: a dump that owns the mojom struct, or `None` if the
    /// pointer is null.
    pub fn move_from(ptr: Option<wire::GlobalMemoryDump>) -> Option<GlobalMemoryDump> {
        ptr.map(|ptr| GlobalMemoryDump::new(ptr.process_dumps, Some(ptr.aggregated_metrics)))
    }

    /// `process_dumps()`.
    pub fn process_dumps(&self) -> &[ProcessDump] {
        &self.process_dumps
    }

    /// `aggregated_metrics()`.
    pub fn aggregated_metrics(&self) -> &AggregatedMetrics {
        &self.aggregated_metrics
    }
}
