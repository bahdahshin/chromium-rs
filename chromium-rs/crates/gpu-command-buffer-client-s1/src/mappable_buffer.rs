// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::MappableBuffer`: a GPU memory buffer that the CPU can map.
//! From `gpu/command_buffer/client/internal/mappable_buffer.h`.
//!
//! This is a trait. The C++ class has only pure virtual methods, and the
//! implementations are in other crates.

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use ui_gfx_s5::gpu_memory_buffer_handle::{GpuMemoryBufferHandle, GpuMemoryBufferType};

/// `MappableBuffer::CopyNativeBufferToShMemCallback`: copies a native buffer
/// into a shared memory region. The `Box` callback is called with the result.
/// A `RepeatingCallback` in C++, so it can be called many times.
pub type CopyNativeBufferToShMemCallback =
    Box<dyn Fn(GpuMemoryBufferHandle, UnsafeSharedMemoryRegion, Box<dyn FnOnce(bool)>)>;

/// A buffer whose planes the CPU maps into its address space.
pub trait MappableBuffer {
    /// Maps each plane of the buffer into the client's address space so it can
    /// be written to by the CPU. This call may block, for instance if the GPU
    /// needs to finish accessing the buffer or if CPU caches need to be
    /// synchronized. Returns false on failure.
    fn map(&mut self) -> bool;

    /// Maps each plane like `map`, but `result_cb` is called with the result.
    /// Implementations may block and call `map` directly. On some platforms the
    /// result callback runs later, on the GPU memory thread, if the GPU service
    /// must do work for the mapping. Do not unmap or get the memory before the
    /// callback runs.
    fn map_async(&mut self, result_cb: Box<dyn FnOnce(bool)>);

    /// Whether `map_async` does not block. Otherwise it calls `map` directly.
    fn async_mapping_is_non_blocking(&self) -> bool;

    /// The memory of a plane. The buffer must have been mapped with `map`
    /// before this is called. The slice may be longer than the plane: it may
    /// reach to the end of the whole mapping.
    fn memory(&mut self, plane: usize) -> &mut [u8];

    /// Unmaps the buffer. Any slice from `memory` must not be used after this.
    fn unmap(&mut self);

    /// The stride in bytes of a plane.
    fn stride(&self, plane: usize) -> i32;

    /// The type of this buffer.
    fn get_type(&self) -> GpuMemoryBufferType;

    /// A platform specific handle for this buffer, which can be sent over IPC.
    /// This duplicates the file handles as needed, so the caller owns the
    /// returned handle.
    fn clone_handle(&self) -> GpuMemoryBufferHandle;

    // `SetUsePreMappedMemory` is only for Windows and is not ported.
}
