// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/shared_memory_limits.h`.

/// The parts of `base::SysInfo` that these headers use. The C++ reads the
/// operating system, so the caller supplies the values: a Linux caller can read
/// `/proc/meminfo` and `sysconf(_SC_PAGESIZE)`.
pub trait SysInfo {
    /// `base::SysInfo::AmountOfTotalPhysicalMemory()`, in bytes.
    fn amount_of_total_physical_memory(&self) -> u64;
    /// `base::SysInfo::VMAllocationGranularity()`, in bytes.
    fn vm_allocation_granularity(&self) -> usize;
}

/// `base::GiB(1)`, in bytes.
const GIB: u64 = 1 << 30;
/// `base::MiB(1)`, in bytes.
const MIB: u64 = 1 << 20;

/// `gpu::SharedMemoryLimits`: the sizes of the shared memory of a context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedMemoryLimits {
    /// The size of the command buffer, in bytes.
    pub command_buffer_size: u32,
    /// The size of the first transfer buffer, in bytes.
    pub start_transfer_buffer_size: u32,
    /// The smallest transfer buffer, in bytes.
    pub min_transfer_buffer_size: u32,
    /// The largest transfer buffer, in bytes.
    pub max_transfer_buffer_size: u32,
    /// The limit of mapped memory before it is reclaimed. `NO_LIMIT` means
    /// there is none.
    pub mapped_memory_reclaim_limit: u32,
    /// The size of one chunk of mapped memory, in bytes.
    pub mapped_memory_chunk_size: u32,
    /// The mapped memory that a texture upload may use, in bytes.
    pub max_mapped_memory_for_texture_upload: u32,
}

impl SharedMemoryLimits {
    /// `SharedMemoryLimits::kNoLimit`.
    pub const NO_LIMIT: u32 = 0;

    /// `SharedMemoryLimits()`. The texture upload limit is 5% of the memory
    /// above 1 GiB, and there is none below that. Devices with 512 MiB or less
    /// get smaller limits.
    pub fn new(sys_info: &dyn SysInfo) -> Self {
        let total = sys_info.amount_of_total_physical_memory();
        let mut limits = Self {
            command_buffer_size: 1024 * 1024,
            start_transfer_buffer_size: 64 * 1024,
            min_transfer_buffer_size: 64 * 1024,
            max_transfer_buffer_size: 16 * 1024 * 1024,
            mapped_memory_reclaim_limit: Self::NO_LIMIT,
            mapped_memory_chunk_size: 2 * 1024 * 1024,
            max_mapped_memory_for_texture_upload: 0,
        };
        // Do not use more than 5% of extra shared memory, and do not use any
        // extra for memory constrained devices (1 GiB or less).
        limits.max_mapped_memory_for_texture_upload = if total > GIB {
            u32::try_from(total / 20).unwrap_or(u32::MAX)
        } else {
            0
        };
        // On memory constrained devices, switch to lower limits.
        if total / MIB <= 512 {
            limits.command_buffer_size = 512 * 1024;
            limits.start_transfer_buffer_size = 32 * 1024;
            limits.min_transfer_buffer_size = 32 * 1024;
            limits.mapped_memory_chunk_size = 256 * 1024;
        }
        limits
    }

    /// `SharedMemoryLimits::ForMailboxContext()`: for contexts that only create
    /// textures, mailbox them and synchronize.
    pub fn for_mailbox_context(sys_info: &dyn SysInfo) -> Self {
        let mut limits = Self::new(sys_info);
        limits.command_buffer_size = 64 * 1024;
        limits.start_transfer_buffer_size = 64 * 1024;
        limits.min_transfer_buffer_size = 64 * 1024;
        limits
    }

    /// `SharedMemoryLimits::ForGPURasterContext()`.
    pub fn for_gpu_raster_context(sys_info: &dyn SysInfo) -> Self {
        let mut limits = Self::new(sys_info);
        limits.command_buffer_size = 64 * 1024;
        // The transfer sizes could be tuned further. Large transfers use the
        // transfer cache, which is backed by mapped memory.
        limits
    }

    /// `SharedMemoryLimits::ForWebGPUContext()`. Most WebGPU commands go through
    /// a transfer buffer, so the command buffer is smaller.
    pub fn for_webgpu_context(sys_info: &dyn SysInfo) -> Self {
        let mut limits = Self::new(sys_info);
        limits.command_buffer_size = 64 * 1024;
        limits
    }

    /// `SharedMemoryLimits::ForDisplayCompositor()`, for the platforms other
    /// than Android. It is the same as [`SharedMemoryLimits::new`].
    pub fn for_display_compositor(sys_info: &dyn SysInfo) -> Self {
        Self::new(sys_info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeSysInfo {
        total: u64,
    }

    impl SysInfo for FakeSysInfo {
        fn amount_of_total_physical_memory(&self) -> u64 {
            self.total
        }
        fn vm_allocation_granularity(&self) -> usize {
            4096
        }
    }

    #[test]
    fn large_devices_get_texture_upload_memory() {
        let sys = FakeSysInfo { total: 8 * GIB };
        let limits = SharedMemoryLimits::new(&sys);
        assert_eq!(
            limits.max_mapped_memory_for_texture_upload,
            (8 * GIB / 20) as u32
        );
        assert_eq!(limits.command_buffer_size, 1024 * 1024);
        assert_eq!(limits.mapped_memory_chunk_size, 2 * 1024 * 1024);
        assert_eq!(
            limits.mapped_memory_reclaim_limit,
            SharedMemoryLimits::NO_LIMIT
        );
    }

    #[test]
    fn one_gib_gets_no_texture_upload_memory() {
        let sys = FakeSysInfo { total: GIB };
        assert_eq!(
            SharedMemoryLimits::new(&sys).max_mapped_memory_for_texture_upload,
            0
        );
    }

    #[test]
    fn small_devices_get_smaller_limits() {
        let sys = FakeSysInfo {
            total: 512 * MIB + MIB - 1,
        };
        let limits = SharedMemoryLimits::new(&sys);
        assert_eq!(limits.command_buffer_size, 512 * 1024);
        assert_eq!(limits.start_transfer_buffer_size, 32 * 1024);
        assert_eq!(limits.min_transfer_buffer_size, 32 * 1024);
        assert_eq!(limits.mapped_memory_chunk_size, 256 * 1024);
        assert_eq!(limits.max_transfer_buffer_size, 16 * 1024 * 1024);
        let just_above = FakeSysInfo { total: 513 * MIB };
        assert_eq!(
            SharedMemoryLimits::new(&just_above).command_buffer_size,
            1024 * 1024
        );
    }

    #[test]
    fn context_kinds_change_the_command_buffer() {
        let sys = FakeSysInfo { total: 8 * GIB };
        let mailbox = SharedMemoryLimits::for_mailbox_context(&sys);
        assert_eq!(mailbox.command_buffer_size, 64 * 1024);
        assert_eq!(mailbox.start_transfer_buffer_size, 64 * 1024);
        assert_eq!(mailbox.min_transfer_buffer_size, 64 * 1024);
        assert_eq!(
            SharedMemoryLimits::for_gpu_raster_context(&sys).command_buffer_size,
            64 * 1024
        );
        assert_eq!(
            SharedMemoryLimits::for_webgpu_context(&sys).command_buffer_size,
            64 * 1024
        );
        assert_eq!(
            SharedMemoryLimits::for_display_compositor(&sys),
            SharedMemoryLimits::new(&sys)
        );
    }

    #[test]
    fn texture_upload_limit_saturates() {
        let sys = FakeSysInfo { total: u64::MAX };
        assert_eq!(
            SharedMemoryLimits::new(&sys).max_mapped_memory_for_texture_upload,
            u32::MAX
        );
    }
}
