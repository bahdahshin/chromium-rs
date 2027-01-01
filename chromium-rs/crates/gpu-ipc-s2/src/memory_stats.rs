// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/memory_stats.h` and `memory_stats.cc`.
//!
//! The C++ keys `process_map` by `base::ProcessId`, which is a plain integer.
//! It is kept as `i32` here, and the map is a `BTreeMap`, which iterates in
//! the same key order as `std::map`.

use std::collections::BTreeMap;

/// `VideoMemoryUsageStats::ProcessStats`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessStats {
    /// The bytes of GPU resources accessible by this process.
    pub video_memory: u64,
    /// Set to true if this process' GPU resource count is inflated because it
    /// is counting other processes' resources (for example, the GPU process
    /// has `has_duplicates` set because it is the aggregate of all processes).
    pub has_duplicates: bool,
}

/// `gpu::VideoMemoryUsageStats`. The byte counts are `u64`, because the struct
/// is sent over IPC between 32-bit and 64-bit processes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoMemoryUsageStats {
    /// The GPU resource consumption of each process, by process id.
    pub process_map: BTreeMap<i32, ProcessStats>,
    /// The total amount of GPU memory allocated at the time of the request.
    pub bytes_allocated: u64,
}

impl VideoMemoryUsageStats {
    /// `VideoMemoryUsageStats::VideoMemoryUsageStats`: no processes, and
    /// `bytes_allocated` of zero. Same as `Default::default()`.
    pub fn new() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_stats_are_empty() {
        let stats = VideoMemoryUsageStats::new();
        assert!(stats.process_map.is_empty());
        assert_eq!(stats.bytes_allocated, 0);
    }

    #[test]
    fn default_process_stats_have_no_memory_and_no_duplicates() {
        let process = ProcessStats::default();
        assert_eq!(process.video_memory, 0);
        assert!(!process.has_duplicates);
    }

    #[test]
    fn copy_keeps_processes() {
        let mut stats = VideoMemoryUsageStats::new();
        stats.process_map.insert(
            42,
            ProcessStats {
                video_memory: 1024,
                has_duplicates: true,
            },
        );
        stats.bytes_allocated = 4096;
        let copy = stats.clone();
        assert_eq!(copy, stats);
        assert_eq!(copy.process_map[&42].video_memory, 1024);
        assert!(copy.process_map[&42].has_duplicates);
    }
}
