// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the TEST_F of `tracing_observer_proto_unittest.cc`.
//!
//! Not ported:
//!
//! - `AddChromeDumpToTraceIfEnabled` and `AsProtoInto`. They check the allocator
//!   dumps, edges and entries that `ProcessMemoryDump::SerializeAllocatorDumpsInto`
//!   and `MemoryAllocatorDump::AsProtoInto` write (`base/trace_event/`). Those
//!   are not in any slice, and the port only passes the snapshot to the
//!   caller's [`SerializeAllocatorDumps`]. A fake serializer would only check
//!   itself.
//!
//! The `AddChromeDumpToTraceIfEnabled_When_TraceLog_Disabled` test is
//! `DISABLED_` on Linux in the C++. It is ported here as well: it checks only the
//! return values, which do not depend on the serializer.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::mojo::public::mojom::base::process_id::ProcessId;
use chromium_mojom::services::resource_coordinator::public::mojom::memory_instrumentation::memory_instrumentation::{
    OSMemDump, VmRegion,
};
use services_network_s13::tracing_observer::MemoryDumpBackend;
use services_on_device_model_s5::trace_event::{
    MemoryDumpDeterminism, MemoryDumpLevelOfDetail, MemoryDumpRequestArgs, MemoryDumpType,
};
use services_tracing_s1::perfetto_data_source_names::MEMORY_INSTRUMENTATION_DATA_SOURCE_NAME;
use services_tracing_s2::chrome_trace_config::{
    MemoryDumpConfig, MemoryDumpLevelOfDetail as ConfigLevelOfDetail,
};
use services_tracing_s2::perfetto_model::{ChromeConfig, DataSourceConfig};

use crate::tracing_observer_proto::{
    memory_maps_as_proto_into, ProcessMemoryDumpSnapshot, ProcessStats, ProcessStatsProcess,
    SerializeAllocatorDumps, SmapsEntry, SmapsPacket, TracePacket, TracePacketPayload,
    TracePacketSink, TracingObserverProto,
};

const TEST_PID: u32 = 1;
const REGIONS_COUNT: u32 = 3;
const RESIDENT_SET_KB: u32 = 1;
const PRIVATE_FOOTPRINT_KB: u32 = 2;
const SHARED_FOOTPRINT_KB: u32 = 3;
/// `base::TimeTicks() + base::Microseconds(100000)`.
const TIMESTAMP_PROTO: u64 = 100_000_000;
/// `base::tracing::kTraceClockId` on Linux.
const TRACE_CLOCK_ID: u32 = 3;

fn timestamp() -> TimeTicks {
    TimeTicks::from_origin(TimeDelta::from_micros(100_000))
}

fn fake_addr_for_vm_region(pid: u32, region_index: u32) -> u64 {
    0x10_0000 * u64::from(pid) * u64::from(region_index + 1)
}

fn fake_size_for_vm_region(pid: u32, region_index: u32) -> u64 {
    4096 * u64::from(pid) * u64::from(region_index + 1)
}

fn fill_memory_map(pid: u32) -> Vec<VmRegion> {
    (0..REGIONS_COUNT)
        .map(|i| VmRegion {
            start_address: fake_addr_for_vm_region(pid, i),
            size_in_bytes: fake_size_for_vm_region(pid, i),
            ..VmRegion::default()
        })
        .collect()
}

fn fake_os_mem_dump(
    resident_set_kb: u32,
    private_footprint_kb: u32,
    shared_footprint_kb: u32,
) -> OSMemDump {
    OSMemDump {
        resident_set_kb,
        peak_resident_set_kb: resident_set_kb,
        is_peak_rss_resettable: true,
        private_footprint_kb,
        shared_footprint_kb,
        private_footprint_swap_kb: 0,
        mappings_count: 0,
        pss_kb: 0,
        swap_pss_kb: 0,
    }
}

fn fill_memory_dump_request_args() -> MemoryDumpRequestArgs {
    MemoryDumpRequestArgs {
        dump_guid: 1,
        dump_type: MemoryDumpType::ExplicitlyTriggered,
        level_of_detail: MemoryDumpLevelOfDetail::Detailed,
        determinism: MemoryDumpDeterminism::ForceGc,
    }
}

/// The `MemoryDumpBackend` of a session: it is active between `begin` and `end`.
struct FakeBackend {
    active: Cell<bool>,
    flushes: Cell<u32>,
}

impl MemoryDumpBackend for FakeBackend {
    fn memory_dump_config_of(&self, _trace_config_json: &str) -> MemoryDumpConfig {
        MemoryDumpConfig {
            allowed_dump_modes: BTreeSet::from([
                ConfigLevelOfDetail::Background,
                ConfigLevelOfDetail::Light,
                ConfigLevelOfDetail::Detailed,
            ]),
            triggers: Vec::new(),
            heap_profiler_breakdown_threshold_bytes: 1024,
        }
    }

    fn is_initialized(&self) -> bool {
        true
    }

    fn setup_for_tracing(&self, _memory_dump_config: &MemoryDumpConfig) {}

    fn teardown_for_tracing(&self) {}

    fn is_tracing_session_active(&self) -> bool {
        self.active.get()
    }

    fn flush_trace_context(&self) {
        self.flushes.set(self.flushes.get() + 1);
    }
}

/// The trace of the session: the packets in the order they were written.
#[derive(Default)]
struct RecordingSink {
    packets: RefCell<Vec<TracePacket>>,
}

impl TracePacketSink for RecordingSink {
    fn write_packets(&self, packets: Vec<TracePacket>) {
        self.packets.borrow_mut().extend(packets);
    }
}

/// `SerializeAllocatorDumps` that writes the pid and the names of the dumps:
/// the part of the snapshot that this class does not write itself.
struct FakeSerializer;

impl SerializeAllocatorDumps for FakeSerializer {
    fn serialize_allocator_dumps_into(
        &self,
        snapshot: &mut crate::tracing_observer_proto::MemoryTrackerSnapshot,
        pid: &ProcessId,
    ) {
        snapshot
            .process_memory_dumps
            .push(ProcessMemoryDumpSnapshot {
                pid: Some(pid.pid as i32),
                allocator_dump_names: Vec::new(),
            });
    }
}

struct Fixture {
    backend: Rc<FakeBackend>,
    sink: Rc<RecordingSink>,
    observer: Rc<TracingObserverProto>,
}

impl Fixture {
    /// `SetUp()`: the instance of the thread is reset, as in C++.
    fn new() -> Self {
        let backend = Rc::new(FakeBackend {
            active: Cell::new(false),
            flushes: Cell::new(0),
        });
        let sink = Rc::new(RecordingSink::default());
        TracingObserverProto::reset_for_testing();
        let observer = TracingObserverProto::get_instance(backend.clone(), sink.clone());
        Self {
            backend,
            sink,
            observer,
        }
    }

    /// `DataSourceTester::BeginTrace(GetTraceConfig())`.
    fn begin_trace(&self) {
        self.backend.active.set(true);
        let config = DataSourceConfig {
            name: MEMORY_INSTRUMENTATION_DATA_SOURCE_NAME.to_owned(),
            chrome_config: Some(ChromeConfig {
                trace_config: Some("disabled-by-default-memory-infra,-*".to_owned()),
                ..ChromeConfig::default()
            }),
            ..DataSourceConfig::default()
        };
        self.observer.start_tracing(1, &config);
    }

    /// `DataSourceTester::EndTracing()`: the packets of the session.
    fn end_tracing(&self) -> Vec<TracePacket> {
        self.observer.stop_tracing(None);
        self.backend.active.set(false);
        std::mem::take(&mut *self.sink.packets.borrow_mut())
    }
}

#[test]
fn add_chrome_dump_to_trace_if_enabled_when_trace_log_disabled() {
    let f = Fixture::new();
    let args = fill_memory_dump_request_args();
    assert!(!f.observer.add_chrome_dump_to_trace_if_enabled(
        &args,
        &ProcessId { pid: TEST_PID },
        &FakeSerializer,
        timestamp(),
    ));
    f.begin_trace();
    assert!(f.observer.add_chrome_dump_to_trace_if_enabled(
        &args,
        &ProcessId { pid: TEST_PID },
        &FakeSerializer,
        timestamp(),
    ));
    let packets = f.end_tracing();
    assert_eq!(packets.len(), 1);
}

#[test]
fn add_os_dump_to_trace_if_enabled_when_trace_log_disabled() {
    let f = Fixture::new();
    let args = fill_memory_dump_request_args();
    let os_dump = fake_os_mem_dump(1, 1, 1);
    let memory_map = fill_memory_map(TEST_PID);
    assert!(!f.observer.add_os_dump_to_trace_if_enabled(
        &args,
        &ProcessId { pid: TEST_PID },
        &os_dump,
        &memory_map,
        timestamp(),
    ));
    f.begin_trace();
    assert!(f.observer.add_os_dump_to_trace_if_enabled(
        &args,
        &ProcessId { pid: TEST_PID },
        &os_dump,
        &memory_map,
        timestamp(),
    ));
    f.end_tracing();
}

#[test]
fn add_os_dump_to_trace_if_enabled() {
    let f = Fixture::new();
    f.begin_trace();
    let args = fill_memory_dump_request_args();
    let os_dump = fake_os_mem_dump(RESIDENT_SET_KB, PRIVATE_FOOTPRINT_KB, SHARED_FOOTPRINT_KB);
    let memory_map = fill_memory_map(TEST_PID);
    assert!(f.observer.add_os_dump_to_trace_if_enabled(
        &args,
        &ProcessId { pid: TEST_PID },
        &os_dump,
        &memory_map,
        timestamp(),
    ));
    let packets = f.end_tracing();
    assert_eq!(packets.len(), 2);

    let process_stats_packet = &packets[0];
    assert_eq!(process_stats_packet.timestamp, Some(TIMESTAMP_PROTO));
    assert_eq!(
        process_stats_packet.timestamp_clock_id,
        Some(TRACE_CLOCK_ID)
    );
    let Some(TracePacketPayload::ProcessStats(process_stats)) = &process_stats_packet.payload
    else {
        panic!("the first packet must be the process stats");
    };
    assert_eq!(
        process_stats,
        &ProcessStats {
            processes: vec![ProcessStatsProcess {
                pid: Some(TEST_PID as i32),
                chrome_private_footprint_kb: Some(PRIVATE_FOOTPRINT_KB),
                chrome_peak_resident_set_kb: Some(RESIDENT_SET_KB),
                is_peak_rss_resettable: Some(true),
            }],
        }
    );

    let smaps_packet = &packets[1];
    assert_eq!(smaps_packet.timestamp, Some(TIMESTAMP_PROTO));
    assert_eq!(smaps_packet.timestamp_clock_id, Some(TRACE_CLOCK_ID));
    let Some(TracePacketPayload::SmapsPacket(smaps)) = &smaps_packet.payload else {
        panic!("the second packet must be the smaps packet");
    };
    assert_eq!(smaps.pid, Some(TEST_PID));
    assert_eq!(smaps.entries.len(), REGIONS_COUNT as usize);
    for (i, entry) in smaps.entries.iter().enumerate() {
        let i = i as u32;
        assert_eq!(
            entry.start_address,
            Some(fake_addr_for_vm_region(TEST_PID, i))
        );
        assert_eq!(
            entry.size_kb,
            Some(fake_size_for_vm_region(TEST_PID, i) / 1024)
        );
    }
}

#[test]
fn add_os_dump_without_memory_maps_writes_only_process_stats() {
    let f = Fixture::new();
    f.begin_trace();
    let args = fill_memory_dump_request_args();
    let os_dump = fake_os_mem_dump(RESIDENT_SET_KB, PRIVATE_FOOTPRINT_KB, SHARED_FOOTPRINT_KB);
    assert!(f.observer.add_os_dump_to_trace_if_enabled(
        &args,
        &ProcessId { pid: TEST_PID },
        &os_dump,
        &[],
        timestamp(),
    ));
    let packets = f.end_tracing();
    assert_eq!(packets.len(), 1);
    assert!(matches!(
        packets[0].payload,
        Some(TracePacketPayload::ProcessStats(_))
    ));
}

#[test]
fn add_chrome_dump_writes_the_snapshot_with_the_level_of_detail() {
    let f = Fixture::new();
    f.begin_trace();
    let args = fill_memory_dump_request_args();
    assert!(f.observer.add_chrome_dump_to_trace_if_enabled(
        &args,
        &ProcessId { pid: TEST_PID },
        &FakeSerializer,
        timestamp(),
    ));
    let packets = f.end_tracing();
    assert_eq!(packets.len(), 1);
    assert_eq!(packets[0].timestamp, Some(TIMESTAMP_PROTO));
    let Some(TracePacketPayload::MemoryTrackerSnapshot(snapshot)) = &packets[0].payload else {
        panic!("the packet must hold the memory snapshot");
    };
    assert_eq!(
        snapshot.level_of_detail,
        Some(crate::tracing_observer_proto::LevelOfDetail::Full)
    );
    assert_eq!(snapshot.process_memory_dumps.len(), 1);
    assert_eq!(snapshot.process_memory_dumps[0].pid, Some(TEST_PID as i32));
}

#[test]
fn chrome_dump_callback_runs_once_after_the_dump_is_written() {
    let f = Fixture::new();
    f.begin_trace();
    let calls = Rc::new(Cell::new(0));
    let counter = calls.clone();
    f.observer
        .set_on_chrome_dump_callback_for_testing(Box::new(move || counter.set(counter.get() + 1)));
    let args = fill_memory_dump_request_args();
    for _ in 0..2 {
        assert!(f.observer.add_chrome_dump_to_trace_if_enabled(
            &args,
            &ProcessId { pid: TEST_PID },
            &FakeSerializer,
            timestamp(),
        ));
    }
    assert_eq!(calls.get(), 1);
    f.end_tracing();
}

#[test]
fn should_add_to_trace_is_false_without_a_session() {
    let f = Fixture::new();
    let args = fill_memory_dump_request_args();
    assert!(!f.observer.should_add_to_trace(&args));
    f.begin_trace();
    assert!(f.observer.should_add_to_trace(&args));
    f.end_tracing();
    assert!(!f.observer.should_add_to_trace(&args));
}

#[test]
fn memory_maps_leave_out_the_fields_that_are_unset_and_filter_the_paths() {
    let region = VmRegion {
        start_address: 0x1000,
        size_in_bytes: 5000,
        module_timestamp: 0,
        module_debugid: String::new(),
        module_debug_path: "/opt/chrome/lib/libfoo.so".to_owned(),
        protection_flags: 5,
        mapped_file: "/usr/lib/bar.so".to_owned(),
        byte_stats_private_dirty_resident: 2048,
        byte_stats_swapped: 1023,
        ..VmRegion::default()
    };
    let mut smaps = SmapsPacket {
        pid: Some(TEST_PID),
        entries: Vec::new(),
    };
    memory_maps_as_proto_into(&[region], &mut smaps, true);
    assert_eq!(
        smaps.entries,
        vec![SmapsEntry {
            start_address: Some(0x1000),
            size_kb: Some(4),
            module_timestamp: None,
            module_debugid: None,
            module_debug_path: Some("libfoo.so".to_owned()),
            protection_flags: Some(5),
            file_name: Some("bar.so".to_owned()),
            proportional_resident_kb: Some(0),
            private_dirty_kb: Some(2),
            private_clean_resident_kb: Some(0),
            shared_dirty_resident_kb: Some(0),
            shared_clean_resident_kb: Some(0),
            swap_kb: Some(0),
        }]
    );
}

#[test]
fn memory_maps_keep_the_paths_when_filtering_is_off() {
    let region = VmRegion {
        mapped_file: "/usr/lib/bar.so".to_owned(),
        ..VmRegion::default()
    };
    let mut smaps = SmapsPacket::default();
    memory_maps_as_proto_into(&[region], &mut smaps, false);
    assert_eq!(
        smaps.entries[0].file_name.as_deref(),
        Some("/usr/lib/bar.so")
    );
}
