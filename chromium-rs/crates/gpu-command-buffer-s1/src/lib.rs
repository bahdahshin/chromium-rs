// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the command buffer headers that the client and the service
//! share, and of the client's discardable handles and font manager.
//!
//! ## Ported files
//!
//! - `gpu/command_buffer/common/buffer.h` and `buffer.cc`: [`buffer`]
//! - `gpu/command_buffer/common/constants.h`: [`constants`]
//! - `gpu/command_buffer/common/command_buffer.h`: [`command_buffer`]
//! - `gpu/command_buffer/common/cmd_buffer_common.h` and `.cc`:
//!   [`cmd_buffer_common`]
//! - `gpu/command_buffer/common/discardable_handle.h` and `.cc`:
//!   [`discardable_handle`]
//! - `gpu/command_buffer/common/context_result.h` and `.cc`: [`context_result`]
//! - `gpu/command_buffer/common/command_buffer_id.h`: [`command_buffer_id`]
//! - `gpu/command_buffer/common/dawn_memory_transfer_handle.h`:
//!   [`dawn_memory_transfer_handle`]
//! - `gpu/command_buffer/client/client_discardable_manager.h` and `.cc`:
//!   [`client_discardable_manager`]
//! - `gpu/command_buffer/client/client_font_manager.h` and `.cc`:
//!   [`client_font_manager`]
//! - `gpu/command_buffer/client/context_support.h`: [`context_support`]
//! - `gpu/command_buffer/client/shared_memory_limits.h`:
//!   [`shared_memory_limits`]
//! - `gpu/command_buffer/client/gpu_control_client.h`: [`gpu_control_client`]
//! - `gpu/command_buffer/client/interface_base.h`: [`interface_base`]
//! - `gpu/command_buffer/client/dawn_wire_client.h` and `.cc`:
//!   [`dawn_wire_client`]
//! - `gpu/command_buffer/client/gpu_switches.h` and `.cc`: [`gpu_switches`]
//! - The export macro headers `gpu/command_buffer/client/gles2_c_lib_export.h`,
//!   `gles2_impl_export.h` and `gpu_command_buffer_client_export.h`, and
//!   `gpu/command_buffer/common/gpu_command_buffer_common_export.h`: no code.
//!   They only set symbol visibility.
//!
//! The unit tests of `client_discardable_manager_unittest.cc`,
//! `discardable_handle_unittest.cc` and `buffer_unittest.cc` are ported, in the
//! `tests` modules of the files above.
//!
//! ## Not ported
//!
//! - `kDXGIKeyedMutexAcquireKey` and `SharedMemoryLimits::ForDisplayCompositor`
//!   with a screen size: they are for Windows and Android only.
//! - Logging (`LOG`, `DLOG`, `DLOG_IF`) and tracing. `DCHECK` is a
//!   `debug_assert!`.
//! - `ClientDiscardableManager::CreateNewAllocation`: it is declared in the
//!   header, but the C++ never defines it.
//! - The Skia strike server (`SkStrikeServer`) and the Dawn wire client
//!   (`dawn::wire::WireClient`). Neither is in the workspace, so they are
//!   traits that the caller supplies.
//! - The `ui/gl/gpu_preference.h` include of `gpu_control_client.h`, which the
//!   interface does not use.
//!
//! ## Tests not ported
//!
//! - None of the C++ unit tests of the slice are left out.
//!
//! ## Differences from the C++
//!
//! - Shared memory is words of [`std::sync::atomic::AtomicI32`], not bytes.
//!   Byte access goes through [`buffer::Buffer::read_bytes`] and
//!   [`buffer::Buffer::write_bytes`], in little-endian order. `as_byte_span`
//!   and `GetSpanData` return copies, not views. A "pointer" is a
//!   byte offset into the buffer, or an index into a slice of entries.
//! - A discardable handle whose byte offset is not a multiple of 4, or that is
//!   outside its buffer, has no word. It cannot be locked or deleted, and the
//!   tests of its state report false.
//! - `base::WritableSharedMemoryMapping` and `base::SysInfo` are not in
//!   `chromium-base`. They are traits that the caller supplies:
//!   [`buffer::WritableSharedMemoryMapping`] and [`shared_memory_limits::SysInfo`].
//! - `MemoryAllocatorDumpGuid(string)` hashes with the `Digest` trait of
//!   `third-party-api`, since cryptography is not written here.
//! - The alignment of a memory buffer is checked, but a larger alignment than
//!   4 bytes cannot be observed in safe Rust.
//! - The command structures are `repr(C)` structs. Their `Set` functions
//!   write the entries into a slice, and return the index after the command,
//!   or `None` if it does not fit. C++ writes past the end.
//! - `CommandBuffer` is a trait with `&mut self` methods. `CreateTransferBuffer`
//!   returns the buffer and the ID as a pair. `InRange` is a free function.
//! - `ClientDiscardableManager` gets the system's allocation granularity from
//!   the caller. `FindAllocation` and `FindExistingAllocation` return tuples
//!   where the C++ has output parameters.
//! - `ClientFontManager` owns the strike server as a boxed trait object, and
//!   the strike server gets the handle manager as a parameter. The C++ strike
//!   server holds a pointer to the manager. The font buffer is written
//!   through the `Client` trait, and nothing is written if the client maps too
//!   little memory.
//! - `ConsoleMessage::message` is bytes, since the service may send bytes that
//!   are not UTF-8.
//! - `ContextSupport` and `InterfaceBase` are complete here. The interface in
//!   `gpu-command-buffer-client-s1` has only the calls that its code uses.
//! - `CommandBufferId` is the type from `gpu-command-buffer-client-s1`, which
//!   the client code already uses.

pub mod buffer;
pub mod client_discardable_manager;
pub mod client_font_manager;
pub mod cmd_buffer_common;
pub mod command_buffer;
pub mod command_buffer_id;
pub mod constants;
pub mod context_result;
pub mod context_support;
pub mod dawn_memory_transfer_handle;
pub mod dawn_wire_client;
pub mod discardable_handle;
pub mod gpu_control_client;
pub mod gpu_switches;
pub mod interface_base;
pub mod shared_memory_limits;
