// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/resource_coordinator/public/cpp/memory_instrumentation/
//! tracing_observer_proto.{h,cc}`.
//!
//! [`TracingObserverProto`] is the version of the memory dump observer that
//! writes the dumps as protobuf `TracePacket`s. The C++ class writes with the
//! generated pbzero types of Perfetto, which no crate of the tree has. The
//! messages that the class writes are therefore the plain structs of this
//! module, with the same fields: [`TracePacket`], [`ProcessStats`],
//! [`SmapsPacket`] and [`MemoryTrackerSnapshot`]. A field that the C++ does not
//! set is `None`, which is what `has_*()` tells in C++.
//!
//! The C++ `DataSourceProxy::Trace` becomes [`TracePacketSink::write_packets`],
//! which the caller implements for its trace session. The C++
//! `SerializeAllocatorDumpsInto` of `base::trace_event::ProcessMemoryDump`
//! becomes [`SerializeAllocatorDumps`], since that code is outside the slice.
//!
//! The base class [`TracingObserver`] is `services-network-s13`. The C++ class
//! inherits from it; here it is held and forwarded to.
//!
//! Differences from the C++:
//!
//! - The C++ `GetInstance()` returns a process wide singleton. This module has a
//!   singleton per thread, which is created by the first call of
//!   [`TracingObserverProto::get_instance`]. Later calls return it, whatever
//!   backend they pass.
//! - `ResetForTesting()` drops the instance of the thread. The next
//!   `get_instance` creates a new one. Pointers from before the reset are not
//!   reused.
//! - `Finalize()` of each packet is not needed: a packet is complete when it is
//!   written.
//! - The C++ `base::Lock` of the callback is not needed on one thread.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeTicks;
use chromium_mojom::mojo::public::mojom::base::process_id::ProcessId;
use chromium_mojom::services::resource_coordinator::public::mojom::memory_instrumentation::memory_instrumentation::{
    OSMemDump, VmRegion,
};
use services_network_s13::tracing_observer::{MemoryDumpBackend, TracingObserver};
use services_on_device_model_s5::trace_event::{MemoryDumpLevelOfDetail, MemoryDumpRequestArgs};
use services_tracing_s2::perfetto_model::{BuiltinClock, DataSourceConfig, TRACE_CLOCK_ID};
use services_tracing_s2::perfetto_traced_process::DataSourceBase;

/// `perfetto::protos::TracePacket`: the fields that this class sets.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TracePacket {
    /// `set_timestamp`, in nanoseconds.
    pub timestamp: Option<u64>,
    /// `set_timestamp_clock_id`.
    pub timestamp_clock_id: Option<u32>,
    /// The one message of the packet.
    pub payload: Option<TracePacketPayload>,
}

/// The messages that a packet of this class carries.
#[derive(Clone, Debug, PartialEq)]
pub enum TracePacketPayload {
    /// `set_memory_tracker_snapshot`.
    MemoryTrackerSnapshot(MemoryTrackerSnapshot),
    /// `set_process_stats`.
    ProcessStats(ProcessStats),
    /// `set_smaps_packet`.
    SmapsPacket(SmapsPacket),
}

/// `perfetto::protos::pbzero::MemoryTrackerSnapshot::LevelOfDetail`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelOfDetail {
    /// `DETAIL_BACKGROUND`.
    Background,
    /// `DETAIL_LIGHT`.
    Light,
    /// `DETAIL_FULL`.
    Full,
}

/// `perfetto::protos::pbzero::MemoryTrackerSnapshot`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct MemoryTrackerSnapshot {
    /// `set_level_of_detail`.
    pub level_of_detail: Option<LevelOfDetail>,
    /// `process_memory_dumps`: one per process, written by
    /// [`SerializeAllocatorDumps`].
    pub process_memory_dumps: Vec<ProcessMemoryDumpSnapshot>,
}

/// `MemoryTrackerSnapshot::ProcessSnapshot`, as far as this class reads it.
/// The allocator dumps and the edges are written by the serializer.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProcessMemoryDumpSnapshot {
    /// `pid`.
    pub pid: Option<i32>,
    /// `allocator_dumps`: the absolute names, in order.
    pub allocator_dump_names: Vec<String>,
}

/// `perfetto::protos::ProcessStats`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProcessStats {
    /// `add_processes()`, in order.
    pub processes: Vec<ProcessStatsProcess>,
}

/// `ProcessStats::Process`: the fields that this class sets.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProcessStatsProcess {
    /// `set_pid`.
    pub pid: Option<i32>,
    /// `set_chrome_private_footprint_kb`.
    pub chrome_private_footprint_kb: Option<u32>,
    /// `set_chrome_peak_resident_set_kb`.
    pub chrome_peak_resident_set_kb: Option<u32>,
    /// `set_is_peak_rss_resettable`.
    pub is_peak_rss_resettable: Option<bool>,
}

/// `perfetto::protos::SmapsPacket`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SmapsPacket {
    /// `set_pid`.
    pub pid: Option<u32>,
    /// `add_entries()`, in order.
    pub entries: Vec<SmapsEntry>,
}

/// `perfetto::protos::SmapsEntry`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SmapsEntry {
    /// `set_start_address`.
    pub start_address: Option<u64>,
    /// `set_size_kb`.
    pub size_kb: Option<u64>,
    /// `set_module_timestamp`. Written only when non-zero.
    pub module_timestamp: Option<u64>,
    /// `set_module_debugid`. Written only when non-empty.
    pub module_debugid: Option<String>,
    /// `set_module_debug_path`. Written only when non-empty.
    pub module_debug_path: Option<String>,
    /// `set_protection_flags`.
    pub protection_flags: Option<u32>,
    /// `set_file_name`.
    pub file_name: Option<String>,
    /// `set_proportional_resident_kb`. Not on macOS or Windows.
    pub proportional_resident_kb: Option<u64>,
    /// `set_private_dirty_kb`. Not on macOS or Windows.
    pub private_dirty_kb: Option<u64>,
    /// `set_private_clean_resident_kb`. Not on macOS or Windows.
    pub private_clean_resident_kb: Option<u64>,
    /// `set_shared_dirty_resident_kb`. Not on macOS or Windows.
    pub shared_dirty_resident_kb: Option<u64>,
    /// `set_shared_clean_resident_kb`. Not on macOS or Windows.
    pub shared_clean_resident_kb: Option<u64>,
    /// `set_swap_kb`. Not on macOS or Windows.
    pub swap_kb: Option<u64>,
}

/// Where the packets of this class go: the `DataSourceProxy::Trace` of the C++.
/// The caller calls [`write_packets`](Self::write_packets) only while a session
/// is active, as the C++ `Trace` runs its lambda only then.
pub trait TracePacketSink {
    /// Writes the packets into the trace, in order: `ctx.NewTracePacket()`.
    fn write_packets(&self, packets: Vec<TracePacket>);
}

/// `base::trace_event::ProcessMemoryDump::SerializeAllocatorDumpsInto`, which
/// writes the allocator dumps of the process into the snapshot. That code is
/// outside the slice, so the caller implements it.
pub trait SerializeAllocatorDumps {
    /// `SerializeAllocatorDumpsInto(memory_snapshot, pid)`.
    fn serialize_allocator_dumps_into(&self, snapshot: &mut MemoryTrackerSnapshot, pid: &ProcessId);
}

/// `base::tracing::kTraceClockId`, the clock of the timestamps.
fn trace_clock_id() -> u32 {
    let BuiltinClock(id) = TRACE_CLOCK_ID;
    id as u32
}

/// `timestamp.since_origin().InNanoseconds()`.
fn timestamp_ns(timestamp: TimeTicks) -> u64 {
    timestamp.since_origin().in_micros().saturating_mul(1000) as u64
}

/// `MemoryDumpLevelOfDetailToProto`.
fn level_of_detail_to_proto(level_of_detail: MemoryDumpLevelOfDetail) -> LevelOfDetail {
    match level_of_detail {
        MemoryDumpLevelOfDetail::Background => LevelOfDetail::Background,
        MemoryDumpLevelOfDetail::Light => LevelOfDetail::Light,
        MemoryDumpLevelOfDetail::Detailed => LevelOfDetail::Full,
    }
}

/// `OsDumpAsProtoInto`.
fn os_dump_as_proto_into(process: &mut ProcessStatsProcess, os_dump: &OSMemDump) {
    process.chrome_private_footprint_kb = Some(os_dump.private_footprint_kb);
    process.chrome_peak_resident_set_kb = Some(os_dump.peak_resident_set_kb);
    process.is_peak_rss_resettable = Some(os_dump.is_peak_rss_resettable);
}

/// `TracingObserverProto`.
pub struct TracingObserverProto {
    /// The base class, which keeps the session state.
    base: RefCell<TracingObserver>,
    backend: Rc<dyn MemoryDumpBackend>,
    sink: Rc<dyn TracePacketSink>,
    /// `on_chrome_dump_callback_for_testing_`: runs once, after a chrome dump
    /// is written.
    on_chrome_dump_callback_for_testing: RefCell<Option<Box<dyn FnOnce()>>>,
}

thread_local! {
    /// `GetInstance()`'s singleton, one per thread.
    static INSTANCE: RefCell<Option<Rc<TracingObserverProto>>> = const { RefCell::new(None) };
}

impl TracingObserverProto {
    /// `TracingObserverProto()`.
    pub fn new(backend: Rc<dyn MemoryDumpBackend>, sink: Rc<dyn TracePacketSink>) -> Self {
        Self {
            base: RefCell::new(TracingObserver::new(backend.clone())),
            backend,
            sink,
            on_chrome_dump_callback_for_testing: RefCell::new(None),
        }
    }

    /// `GetInstance()`: the singleton of this thread. The first call creates
    /// it with `backend` and `sink`.
    pub fn get_instance(
        backend: Rc<dyn MemoryDumpBackend>,
        sink: Rc<dyn TracePacketSink>,
    ) -> Rc<Self> {
        INSTANCE.with(|slot| {
            slot.borrow_mut()
                .get_or_insert_with(|| Rc::new(Self::new(backend, sink)))
                .clone()
        })
    }

    /// `ResetForTesting()`: the instance of this thread is dropped, so that the
    /// next [`get_instance`](Self::get_instance) makes a new one.
    pub fn reset_for_testing() {
        // Taken out first: dropping the instance can drop the callbacks it holds.
        let instance = INSTANCE.with(|slot| slot.borrow_mut().take());
        drop(instance);
    }

    /// `ShouldAddToTrace()` of the base class.
    pub fn should_add_to_trace(&self, args: &MemoryDumpRequestArgs) -> bool {
        self.base.borrow().should_add_to_trace(args)
    }

    /// `DataSourceBase::StartTracing` of the base class, for the session that
    /// the caller starts.
    pub fn start_tracing(&self, data_source_id: u64, data_source_config: &DataSourceConfig) {
        self.base
            .borrow_mut()
            .start_tracing(data_source_id, data_source_config);
    }

    /// `DataSourceBase::StopTracing` of the base class. The callback, if any,
    /// runs when the session has stopped.
    pub fn stop_tracing(&self, stop_complete_callback: Option<Box<dyn FnOnce()>>) {
        self.base.borrow_mut().stop_tracing(stop_complete_callback);
    }

    /// `DataSourceProxy::Trace` followed by `Flush({})`: the packets go to the
    /// sink while a session uses this data source, then the context is flushed.
    fn trace(&self, packets: Vec<TracePacket>) {
        if !self.backend.is_tracing_session_active() {
            return;
        }
        self.sink.write_packets(packets);
        self.backend.flush_trace_context();
    }

    /// `AddChromeDumpToTraceIfEnabled()`. Returns false, and writes nothing,
    /// unless the dump is allowed by the active session.
    pub fn add_chrome_dump_to_trace_if_enabled(
        &self,
        args: &MemoryDumpRequestArgs,
        pid: &ProcessId,
        process_memory_dump: &dyn SerializeAllocatorDumps,
        timestamp: TimeTicks,
    ) -> bool {
        if !self.should_add_to_trace(args) {
            return false;
        }
        let mut snapshot = MemoryTrackerSnapshot {
            level_of_detail: Some(level_of_detail_to_proto(args.level_of_detail)),
            process_memory_dumps: Vec::new(),
        };
        process_memory_dump.serialize_allocator_dumps_into(&mut snapshot, pid);
        self.trace(vec![TracePacket {
            timestamp: Some(timestamp_ns(timestamp)),
            timestamp_clock_id: Some(trace_clock_id()),
            payload: Some(TracePacketPayload::MemoryTrackerSnapshot(snapshot)),
        }]);
        // The callback is taken out before it runs, so that it can set another.
        let callback = self.on_chrome_dump_callback_for_testing.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
        true
    }

    /// `AddOsDumpToTraceIfEnabled()`. Writes the process stats, and the smaps
    /// packet when there are memory maps. Returns false, and writes nothing,
    /// unless the dump is allowed by the active session.
    pub fn add_os_dump_to_trace_if_enabled(
        &self,
        args: &MemoryDumpRequestArgs,
        pid: &ProcessId,
        os_dump: &OSMemDump,
        memory_maps: &[VmRegion],
        timestamp: TimeTicks,
    ) -> bool {
        if !self.should_add_to_trace(args) {
            return false;
        }
        let mut process = ProcessStatsProcess {
            pid: Some(pid.pid as i32),
            ..ProcessStatsProcess::default()
        };
        os_dump_as_proto_into(&mut process, os_dump);
        let mut packets = vec![TracePacket {
            timestamp: Some(timestamp_ns(timestamp)),
            timestamp_clock_id: Some(trace_clock_id()),
            payload: Some(TracePacketPayload::ProcessStats(ProcessStats {
                processes: vec![process],
            })),
        }];
        if !memory_maps.is_empty() {
            let mut smaps = SmapsPacket {
                pid: Some(pid.pid),
                entries: Vec::new(),
            };
            memory_maps_as_proto_into(memory_maps, &mut smaps, false);
            packets.push(TracePacket {
                timestamp: Some(timestamp_ns(timestamp)),
                timestamp_clock_id: Some(trace_clock_id()),
                payload: Some(TracePacketPayload::SmapsPacket(smaps)),
            });
        }
        self.trace(packets);
        true
    }

    /// `SetOnChromeDumpCallbackForTesting()`.
    pub fn set_on_chrome_dump_callback_for_testing(&self, callback: Box<dyn FnOnce()>) {
        *self.on_chrome_dump_callback_for_testing.borrow_mut() = Some(callback);
    }
}

/// `MemoryMapsAsProtoInto`: appends one entry per memory region to `smaps`.
pub fn memory_maps_as_proto_into(
    memory_maps: &[VmRegion],
    smaps: &mut SmapsPacket,
    is_argument_filtering_enabled: bool,
) {
    for region in memory_maps {
        let mut entry = SmapsEntry {
            start_address: Some(region.start_address),
            size_kb: Some(region.size_in_bytes / 1024),
            protection_flags: Some(region.protection_flags),
            file_name: Some(TracingObserver::apply_path_filtering(
                &region.mapped_file,
                is_argument_filtering_enabled,
            )),
            ..SmapsEntry::default()
        };
        if region.module_timestamp != 0 {
            entry.module_timestamp = Some(region.module_timestamp);
        }
        if !region.module_debugid.is_empty() {
            entry.module_debugid = Some(region.module_debugid.clone());
        }
        if !region.module_debug_path.is_empty() {
            entry.module_debug_path = Some(TracingObserver::apply_path_filtering(
                &region.module_debug_path,
                is_argument_filtering_enabled,
            ));
        }
        // The following stats are only well defined on Linux-derived systems,
        // so they are set on Linux and ChromeOS, and not on macOS or Windows.
        entry.proportional_resident_kb = Some(region.byte_stats_proportional_resident / 1024);
        entry.private_dirty_kb = Some(region.byte_stats_private_dirty_resident / 1024);
        entry.private_clean_resident_kb = Some(region.byte_stats_private_clean_resident / 1024);
        entry.shared_dirty_resident_kb = Some(region.byte_stats_shared_dirty_resident / 1024);
        entry.shared_clean_resident_kb = Some(region.byte_stats_shared_clean_resident / 1024);
        entry.swap_kb = Some(region.byte_stats_swapped / 1024);
        smaps.entries.push(entry);
    }
}
