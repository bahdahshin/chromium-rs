// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/gpu_fence.h` and `gpu_fence.cc`.
//!
//! The fence waits and status queries use the Linux sync file calls
//! (`sync_wait`, `sync_file_info`). Those are operating system calls, so the
//! caller supplies them with the [`SyncFile`] trait.
//!
//! `AsClientGpuFence` and `FromClientGpuFence` cast between the object and the
//! GLES interface's `ClientGpuFence` pointer. That needs unsafe code, so they
//! are not ported.

use std::os::fd::RawFd;

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_gfx_s1::gpu_fence_handle::GpuFenceHandle;

/// The status of a fence, `GpuFence::FenceStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FenceStatus {
    Signaled,
    NotSignaled,
    Invalid,
}

/// What `sync_file_info` reports for a sync file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncFileInfo {
    /// 1 when the file has signalled, 0 when it has not, and negative on an
    /// error.
    pub status: i32,
    /// The timestamp in nanoseconds of each fence in the file, in order.
    pub fence_timestamps_ns: Vec<u64>,
}

/// The Linux sync file calls that the fence functions use.
pub trait SyncFile {
    /// `sync_wait(fd, timeout_ms)`. Returns true when the call succeeds.
    fn sync_wait(&self, fd: RawFd, timeout_ms: i32) -> bool;

    /// `sync_file_info(fd)` and the fence timestamps. Returns None when the
    /// call fails.
    fn sync_file_info(&self, fd: RawFd) -> Option<SyncFileInfo>;
}

/// An object that owns a [`GpuFenceHandle`] and releases its resources when
/// it is dropped.
#[derive(Debug)]
pub struct GpuFence {
    fence_handle: GpuFenceHandle,
}

impl GpuFence {
    /// Takes ownership of the resources of `fence_handle`.
    pub fn new(fence_handle: GpuFenceHandle) -> Self {
        GpuFence { fence_handle }
    }

    /// The handle owned by this fence. To send it over IPC, duplicate it.
    pub fn get_gpu_fence_handle(&self) -> &GpuFenceHandle {
        &self.fence_handle
    }

    /// Waits for the fence to become ready. Returns true when the wait
    /// succeeded, or when there is no fence. The C++ aborts when the wait
    /// fails. This port reports it as false.
    pub fn wait(&self, sync: &dyn SyncFile) -> bool {
        if self.fence_handle.is_null() {
            return true;
        }
        match self.fence_handle.peek() {
            // -1 as the timeout waits without a limit.
            Some(fd) => sync.sync_wait(fd, -1),
            None => false,
        }
    }

    /// The status of the sync file `fd`. When the fence has signalled, sets
    /// `time` to the latest timestamp of its fences.
    pub fn get_status_change_time(
        sync: &dyn SyncFile,
        fd: RawFd,
        time: &mut TimeTicks,
    ) -> FenceStatus {
        let info = match sync.sync_file_info(fd) {
            Some(info) => info,
            None => return FenceStatus::Invalid,
        };
        if info.status < 0 {
            return FenceStatus::Invalid;
        }
        // Not signalled yet.
        if info.status != 1 {
            return FenceStatus::NotSignaled;
        }
        let timestamp_ns = info.fence_timestamps_ns.iter().copied().max().unwrap_or(0);
        if timestamp_ns == 0 {
            return FenceStatus::Invalid;
        }
        // `base::Nanoseconds` keeps microseconds, rounding towards zero.
        let micros = (timestamp_ns as i64) / 1000;
        *time = TimeTicks::from_origin(TimeDelta::from_micros(micros));
        FenceStatus::Signaled
    }

    /// The latest timestamp of the fence. It is the default time when the
    /// fence has no sync file or the status cannot be read.
    pub fn get_max_timestamp(&self, sync: &dyn SyncFile) -> TimeTicks {
        let mut timestamp = TimeTicks::from_origin(TimeDelta::from_micros(0));
        if let Some(fd) = self.fence_handle.peek() {
            Self::get_status_change_time(sync, fd, &mut timestamp);
        }
        timestamp
    }
}
