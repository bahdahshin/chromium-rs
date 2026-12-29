// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests for `memory_tracking`. The C++ file has no unit test, so the expected
//! values are derived from `memory_tracking.cc`.

use std::sync::{Arc, Mutex};

use gpu_command_buffer_client_s1::sync_token::CommandBufferId;

use crate::gpu_peak_memory::{get_allocation_source_name, GpuPeakMemoryAllocationSource};
use crate::memory_tracking::{MemoryTracker, MemoryTrackerObserver, MemoryTypeTracker};

#[derive(Default)]
struct RecordingObserver {
    changes: Mutex<Vec<(u64, u64, u64, GpuPeakMemoryAllocationSource)>>,
}

impl MemoryTrackerObserver for RecordingObserver {
    fn on_memory_allocated_change(
        &self,
        id: CommandBufferId,
        old_size: u64,
        new_size: u64,
        source: GpuPeakMemoryAllocationSource,
    ) {
        if let Ok(mut changes) = self.changes.lock() {
            changes.push((id.get_unsafe_value(), old_size, new_size, source));
        }
    }
}

#[test]
fn allocation_source_names() {
    assert_eq!(
        get_allocation_source_name(GpuPeakMemoryAllocationSource::Unknown),
        "Unknown"
    );
    assert_eq!(
        get_allocation_source_name(GpuPeakMemoryAllocationSource::CommandBuffer),
        "CommandBuffer"
    );
    assert_eq!(
        get_allocation_source_name(GpuPeakMemoryAllocationSource::SharedContextState),
        "SharedContextState"
    );
    assert_eq!(
        get_allocation_source_name(GpuPeakMemoryAllocationSource::SharedImageStub),
        "SharedImageStub"
    );
    assert_eq!(
        get_allocation_source_name(GpuPeakMemoryAllocationSource::Skia),
        "Skia"
    );
    assert_eq!(
        get_allocation_source_name(GpuPeakMemoryAllocationSource::WebNn),
        "WebNN"
    );
}

#[test]
fn tracing_track_name_format() {
    let name = MemoryTracker::get_tracing_track_name(
        0xab,
        CommandBufferId::from_unsafe_value(0x1_0000_0002),
        GpuPeakMemoryAllocationSource::Skia,
    );
    assert_eq!(name, "MemoryTracker-0xab-0x100000002 (Skia)");
}

#[test]
fn client_id_and_context_group_id() {
    let tracker = MemoryTracker::new(
        CommandBufferId::from_unsafe_value((7u64 << 32) | 5),
        9,
        None,
        GpuPeakMemoryAllocationSource::Unknown,
    );
    assert_eq!(tracker.client_id(), 7);
    assert_eq!(tracker.context_group_tracing_id(), (7u64 << 32) | 5);
    assert_eq!(tracker.client_tracing_id(), 9);
    assert_eq!(tracker.get_size(), 0);
}

#[test]
fn tracker_reports_changes_to_observer() {
    let observer = Arc::new(RecordingObserver::default());
    let tracker = MemoryTracker::new(
        CommandBufferId::from_unsafe_value(3),
        0,
        Some(Arc::clone(&observer) as Arc<dyn MemoryTrackerObserver>),
        GpuPeakMemoryAllocationSource::Skia,
    );
    tracker.track_memory_allocated_change(100);
    tracker.track_memory_allocated_change(-40);
    assert_eq!(tracker.get_size(), 60);
    tracker.track_memory_allocated_change(-60);
    assert_eq!(tracker.get_size(), 0);
    let changes = observer
        .changes
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    assert_eq!(
        changes,
        vec![
            (3, 0, 100, GpuPeakMemoryAllocationSource::Skia),
            (3, 100, 60, GpuPeakMemoryAllocationSource::Skia),
            (3, 60, 0, GpuPeakMemoryAllocationSource::Skia),
        ]
    );
}

#[test]
fn type_tracker_forwards_allocations_and_frees() {
    let tracker = Arc::new(MemoryTracker::new_for_testing());
    let type_tracker = MemoryTypeTracker::new(Some(Arc::clone(&tracker)));
    type_tracker.track_mem_alloc(64);
    type_tracker.track_mem_alloc(0);
    assert_eq!(type_tracker.get_mem_represented(), 64);
    assert_eq!(tracker.get_size(), 64);
    type_tracker.track_mem_free(24);
    assert_eq!(type_tracker.get_mem_represented(), 40);
    assert_eq!(tracker.get_size(), 40);
    type_tracker.track_mem_free(40);
    assert!(type_tracker.memory_tracker().is_some());
}

#[test]
fn type_tracker_without_tracker_keeps_its_count() {
    let type_tracker = MemoryTypeTracker::new(None);
    type_tracker.track_mem_alloc(10);
    assert_eq!(type_tracker.get_mem_represented(), 10);
    assert!(type_tracker.memory_tracker().is_none());
    type_tracker.track_mem_free(10);
}
