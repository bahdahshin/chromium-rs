// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/memory_tracking.h` and `.cc`.
//!
//! A [`MemoryTracker`] propagates the memory used by one context group to the
//! peak memory monitor. A [`MemoryTypeTracker`] tracks one kind of memory and
//! forwards each change to a [`MemoryTracker`].

use std::sync::{Arc, Mutex};

use gpu_command_buffer_client_s1::sync_token::CommandBufferId;

use crate::gpu_peak_memory::{get_allocation_source_name, GpuPeakMemoryAllocationSource};

/// `MemoryTracker::Observer`: sees every change in memory that a
/// [`MemoryTracker`] is notified of. Used by the peak memory monitor only.
pub trait MemoryTrackerObserver: Send + Sync {
    /// `OnMemoryAllocatedChange`.
    fn on_memory_allocated_change(
        &self,
        id: CommandBufferId,
        old_size: u64,
        new_size: u64,
        source: GpuPeakMemoryAllocationSource,
    );
}

/// `gpu::MemoryTracker`: the memory used by one context group. It is thread
/// safe. Its tracing counter track is not ported.
pub struct MemoryTracker {
    command_buffer_id: CommandBufferId,
    client_tracing_id: u64,
    peak_memory_monitor: Option<Arc<dyn MemoryTrackerObserver>>,
    allocation_source: GpuPeakMemoryAllocationSource,
    // `mem_traker_size_`, guarded by `memory_tracker_lock_`.
    mem_tracker_size: Mutex<u64>,
}

impl MemoryTracker {
    /// `MemoryTracker(command_buffer_id, client_tracing_id,
    /// peak_memory_monitor, source)`.
    pub fn new(
        command_buffer_id: CommandBufferId,
        client_tracing_id: u64,
        peak_memory_monitor: Option<Arc<dyn MemoryTrackerObserver>>,
        source: GpuPeakMemoryAllocationSource,
    ) -> Self {
        Self {
            command_buffer_id,
            client_tracing_id,
            peak_memory_monitor,
            allocation_source: source,
            mem_tracker_size: Mutex::new(0),
        }
    }

    /// `MemoryTracker()`, for testing only: no ID, no tracing ID, no monitor
    /// and the source `Unknown`.
    pub fn new_for_testing() -> Self {
        Self::new(
            CommandBufferId::from_unsafe_value(0),
            0,
            None,
            GpuPeakMemoryAllocationSource::Unknown,
        )
    }

    /// `TrackMemoryAllocatedChange(delta)`. Memory is never taken away below
    /// zero: a negative `delta` larger than the size is a DCHECK failure.
    pub fn track_memory_allocated_change(&self, delta: i64) {
        let mut size = self
            .mem_tracker_size
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        debug_assert!(delta >= 0 || *size >= delta.unsigned_abs());
        let old_size = *size;
        *size = size.wrapping_add_signed(delta);
        if let Some(monitor) = &self.peak_memory_monitor {
            monitor.on_memory_allocated_change(
                self.command_buffer_id,
                old_size,
                *size,
                self.allocation_source,
            );
        }
    }

    /// `GetSize()`.
    pub fn get_size(&self) -> u64 {
        *self
            .mem_tracker_size
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// `ClientTracingId()`.
    pub fn client_tracing_id(&self) -> u64 {
        self.client_tracing_id
    }

    /// `ClientId()`: the channel ID, which is the upper 32 bits of the
    /// command buffer ID (`ChannelIdFromCommandBufferId`).
    pub fn client_id(&self) -> i32 {
        (self.command_buffer_id.get_unsafe_value() >> 32) as i32
    }

    /// `ContextGroupTracingId()`.
    pub fn context_group_tracing_id(&self) -> u64 {
        self.command_buffer_id.get_unsafe_value()
    }

    /// `GetTracingTrackName`: the name of the tracing track.
    pub fn get_tracing_track_name(
        client_tracing_id: u64,
        command_buffer_id: CommandBufferId,
        source: GpuPeakMemoryAllocationSource,
    ) -> String {
        format!(
            "MemoryTracker-0x{:x}-0x{:x} ({})",
            client_tracing_id,
            command_buffer_id.get_unsafe_value(),
            get_allocation_source_name(source)
        )
    }
}

impl Drop for MemoryTracker {
    /// The C++ destructor DCHECKs that no memory is left tracked.
    fn drop(&mut self) {
        debug_assert_eq!(self.get_size(), 0);
    }
}

/// `gpu::MemoryTypeTracker`: tracks one type of memory (buffers, textures or
/// renderbuffers) and forwards the changes to a [`MemoryTracker`]. It is
/// thread safe. Its memory tracker must outlive it.
pub struct MemoryTypeTracker {
    memory_tracker: Option<Arc<MemoryTracker>>,
    // `mem_represented_`, guarded by `lock_`.
    mem_represented: Mutex<usize>,
}

impl MemoryTypeTracker {
    /// `MemoryTypeTracker(memory_tracker)`.
    pub fn new(memory_tracker: Option<Arc<MemoryTracker>>) -> Self {
        Self {
            memory_tracker,
            mem_represented: Mutex::new(0),
        }
    }

    /// `memory_tracker()`: the tracker that changes are forwarded to.
    pub fn memory_tracker(&self) -> Option<&MemoryTracker> {
        self.memory_tracker.as_deref()
    }

    fn lock_represented(&self) -> std::sync::MutexGuard<'_, usize> {
        self.mem_represented
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// `TrackMemAlloc(bytes)`.
    pub fn track_mem_alloc(&self, bytes: usize) {
        let mut represented = self.lock_represented();
        *represented = represented.wrapping_add(bytes);
        if let Some(tracker) = &self.memory_tracker {
            if bytes != 0 {
                tracker.track_memory_allocated_change(bytes as i64);
            }
        }
    }

    /// `TrackMemFree(bytes)`.
    pub fn track_mem_free(&self, bytes: usize) {
        let mut represented = self.lock_represented();
        debug_assert!(bytes <= *represented);
        *represented = represented.wrapping_sub(bytes);
        if let Some(tracker) = &self.memory_tracker {
            if bytes != 0 {
                tracker.track_memory_allocated_change((bytes as i64).wrapping_neg());
            }
        }
    }

    /// `GetMemRepresented()`.
    pub fn get_mem_represented(&self) -> usize {
        *self.lock_represented()
    }
}

impl Drop for MemoryTypeTracker {
    /// The C++ destructor DCHECKs that no memory is left represented.
    fn drop(&mut self) {
        debug_assert_eq!(self.get_mem_represented(), 0);
    }
}
