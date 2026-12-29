// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `gpu/command_buffer/client` (the second
//! slice): the command buffer helper, the fenced allocator, the mapped memory
//! manager, the Dawn memory transfer service, the GPU control interface, and
//! the logging switch. It also ports `gpu/command_buffer/service/sequence_id.h`.
//!
//! ## Files ported
//!
//! - `gpu/command_buffer/client/cmd_buffer_helper.h` and `.cc`:
//!   [`cmd_buffer_helper`]
//! - `gpu/command_buffer/client/fenced_allocator.h` and `.cc`:
//!   [`fenced_allocator`]
//! - `gpu/command_buffer/client/mapped_memory.h` and `.cc`: [`mapped_memory`]
//! - `gpu/command_buffer/client/dawn_client_memory_transfer_service.h` and
//!   `.cc`: [`dawn_client_memory_transfer_service`]
//! - `gpu/command_buffer/client/gpu_control.h`: [`gpu_control`]
//! - `gpu/command_buffer/client/logging.h` and `.cc`: [`logging`]
//! - `gpu/command_buffer/client/ref_counted.h`: [`ref_counted`], which has no
//!   code.
//! - `gpu/command_buffer/service/sequence_id.h`: [`sequence_id`]
//!
//! The unit test `gpu/command_buffer/client/mapped_memory_unittest.cc` is
//! ported in the `mapped_memory_tests` module, with a fake command buffer.
//!
//! ## Not ported
//!
//! - `TRACE_EVENT0` and the `LOG` and `CHECK` macros of `base/logging.h`.
//!   `DCHECK` is a `debug_assert!`, and `CHECK` is an `assert!`, which is
//!   listed under "# Panics" in the functions that have one.
//! - `MemoryDumpManager::GetTracingProcessId()`. The process ID is a
//!   parameter of `on_memory_dump`, and the tracing library is a trait in
//!   [`memory_dump`].
//! - `base::Lock` and `base::OnceClosure`. There is no lock type in
//!   `chromium-base`, so `set_lock` takes an `Arc<Mutex<()>>`, and callbacks
//!   are boxed `FnOnce`.
//! - `ClientBuffer` and `ClientGpuFence` are opaque handles. Their C structs
//!   are not defined anywhere, so they are integers here.
//! - `gpu::webgpu::MemoryTransferHandle` and Dawn's `WireClient` base. Dawn is
//!   not in the workspace, so [`dawn_client_memory_transfer_service`] defines
//!   its `MemoryTransferService` and `MemoryHandle` as traits.
//! - `gpu/command_buffer/client/gles2_c_lib_export.h` and the other export
//!   macros: they only set symbol visibility.
//!
//! ## Tests not ported
//!
//! - `cmd_buffer_helper` has no unit test in the C++ slice. Its tests were
//!   written from the C++ code, not ported from a file.
//!
//! ## Differences from the C++
//!
//! - The helper owns its command buffer as a boxed trait object. The
//!   [`mapped_memory::MappedMemoryManager`], the chunks and the scoped
//!   pointers share the helper as `Rc<RefCell<CommandBufferHelper>>`, which is
//!   the C++ raw pointer, and the manager is a shared handle.
//! - Pointers are not used. An allocation is a [`mapped_memory::MappedBlock`]:
//!   the chunk, the offset and the size, which can be read and written. Its
//!   `address()` gives the pair of the chunk and the offset, which is what
//!   `data()` compares. A failed allocation gives an empty block, and the C++
//!   leaves its out parameters alone.
//! - [`fenced_allocator::FencedAllocator`] takes the helper as a parameter of
//!   the methods that can wait for a token. Its wrapper returns offsets, not
//!   spans.
//! - Command words are written into the ring buffer's atomic words with
//!   `Buffer::write_bytes`. Skipped entries of a noop are not written.
//! - `base::TimeTicks::Now()` is `std::time::Instant::now()`, since the
//!   `chromium-base` clock is injected and not global.
//! - `MappedMemoryManager::AllocTyped` returns the bytes of the elements, not a
//!   span of `T`.
//! - `ScopedDedicatedChunk` refers to its manager by a weak reference. If the
//!   manager is gone, the chunk is dropped without a call into it.
//! - `NOTREACHED()` in `Free` and `FreePendingToken` is a `debug_assert!`.
//! - `LogSettings` reads the process command line through
//!   `std::env::args`, and the logging macro prints with `eprintln!`.

pub mod cmd_buffer_helper;
pub mod dawn_client_memory_transfer_service;
pub mod fenced_allocator;
pub mod gpu_control;
pub mod logging;
pub mod mapped_memory;
pub mod memory_dump;
pub mod ref_counted;
pub mod sequence_id;

#[cfg(test)]
mod tests {
    #[test]
    fn crate_builds() {}
}
