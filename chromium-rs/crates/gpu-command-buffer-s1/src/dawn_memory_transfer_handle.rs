// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/dawn_memory_transfer_handle.h`.

/// `gpu::webgpu::TransferBufferType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u32)]
pub enum TransferBufferType {
    /// The buffer is part of a shared transfer buffer.
    #[default]
    Shared = 0,
    /// The buffer has its own shared memory.
    Dedicated = 1,
}

/// `gpu::webgpu::MemoryTransferHandle`: where the data of a WebGPU transfer
/// buffer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MemoryTransferHandle {
    /// The size of the transfer, in bytes.
    pub size: u32,
    /// The ID of the shared memory.
    pub shm_id: i32,
    /// The offset of the data in the shared memory, in bytes.
    pub shm_offset: u32,
    /// The kind of the transfer buffer.
    pub type_: TransferBufferType,
}
