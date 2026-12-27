// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `gpu/command_buffer` (the ninth slice),
//! together with `crypto/chaps_support` and `media/formats/hls/items`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `media/formats/hls/items.{h,cc}`: [`media::formats::hls::items`]. Complete,
//!   with its unit test file.
//! - `crypto/chaps_support.{h,cc}`: [`crypto::chaps_support`]. Complete. The
//!   NSS and `dlopen` calls are the trait `ChapsPlatform`.
//! - `gpu/command_buffer/client/buffer_tracker.{h,cc}`:
//!   [`gpu::command_buffer::client::buffer_tracker`]. Complete, with its unit
//!   test file.
//! - `gpu/command_buffer/client/readback_buffer_shadow_tracker.{h,cc}`:
//!   [`gpu::command_buffer::client::readback_buffer_shadow_tracker`]. Complete,
//!   with its unit test file.
//! - `gpu/command_buffer/client/gles2_cmd_helper.{h,cc}`: the type alias
//!   `GLES2CmdHelper`. Only partly ported, see below.
//! - `gpu/command_buffer/client/gles2_interface.{h,cc}`:
//!   [`gpu::command_buffer::client::gles2_interface`]. Only partly ported, see
//!   below.
//! - `gpu/command_buffer/common/gles2_cmd_format.{h,cc}`:
//!   [`gpu::command_buffer::common::gles2_cmd_format`]. Only partly ported.
//! - `gpu/command_buffer/service/command_buffer_service.{h,cc}`:
//!   [`gpu::command_buffer::service::command_buffer_service`]. Complete, with
//!   its unit test file.
//! - `gpu/command_buffer/client/shared_image_interface.{h,cc}`: not ported.
//!
//! The files `gpu/command_buffer/client/client_test_helper.h` and
//! `gpu/command_buffer/service/transfer_buffer_manager.h` are in no crate. The
//! client tests use [`gpu::command_buffer::client::client_test_helper`], a fake
//! command buffer written for this crate.
//!
//! ## Not ported
//!
//! - `gpu/command_buffer/client/shared_image_interface.{h,cc}`. The header is
//!   a class with about 25 virtual methods, and it uses the shared image
//!   types of `ClientSharedImage`, `SharedImageInfo`, mojo pools and GPU
//!   channel observers. None of these is ported as a trait in this crate. The
//!   source file has the default bodies of those methods, which call
//!   `NOTREACHED()`. They are not written here either.
//! - `gpu/command_buffer/client/gles2_cmd_helper.h` includes
//!   `gles2_cmd_helper_autogen.h`, and `gpu/command_buffer/client/gles2_interface.h`
//!   includes `gles2_interface_autogen.h`. Neither generated header is in any
//!   crate, so the GLES2 command methods of the helper and the GL entry points
//!   of the interface are not ported. The helper's constructor and the
//!   interface's default methods are.
//! - `gpu/command_buffer/common/gles2_cmd_format.h` includes
//!   `gles2_cmd_format_autogen.h`. The `cmds` namespace (the command structs)
//!   is not ported. `QuerySync`, whose layout the header asserts, is in that
//!   generated header too.
//! - `GetCommandName` in `gles2_cmd_format.cc`. It needs `GLES2_COMMAND_LIST`
//!   and `kFirstGLES2Command` from `gles2_cmd_ids_autogen.h`, which no crate
//!   has.
//! - `gpu/command_buffer/service/command_buffer_service.cc`:
//!   `AppleGpuMemoryDumpProvider` is only compiled for macOS. The feature
//!   check of `GetCommandBufferSliceSize` is the caller's choice (see below).
//! - `crypto/chaps_support.cc`: `base::ScopedBlockingCall`, which raises the
//!   thread pool capacity during the NSS call. This crate has no thread pool.
//!   The `LOG(ERROR)` and `DVLOG` lines are not written.
//! - `gpu/command_buffer/service/command_buffer_service.cc`: the `DLOG_IF`
//!   for a release count that goes back is not written. The `TRACE_EVENT` and
//!   `TRACE_COUNTER` calls are not written.
//! - `DCHECK` and `CHECK` of the ported files are `debug_assert!` and
//!   `assert!`. No log line is written for them.
//!
//! ## Tests not ported
//!
//! - No C++ test of this crate is left out: `buffer_tracker_unittest.cc` (4
//!   tests), `readback_buffer_shadow_tracker_unittest.cc` (1 test),
//!   `command_buffer_service_unittest.cc` (13 tests) and
//!   `media/formats/hls/items_unittest.cc` (5 tests) are ported.
//!
//! ## Differences from the C++
//!
//! - `MappedMemoryManager` returns a `MappedBlock` where C++ returns a span.
//!   A buffer's address is that block, and an empty block is the null
//!   address.
//! - `BufferTracker` and `ReadbackBufferShadowTracker` return
//!   `Rc<Buffer>` where C++ returns `Buffer*`. A `Buffer` keeps its fields
//!   in `Cell`s and `RefCell`s, so its methods take `&self`. The readback
//!   list holds `Weak<Buffer>`, which is C++'s `WeakPtr`. A `Buffer` that
//!   a caller still holds after `remove_buffer` is not freed, where the C++
//!   object would be deleted.
//! - `BufferTracker::create_buffer` converts the 64-bit size to the 32-bit
//!   size of `Buffer` with `as`, which drops the high bits, as the implicit
//!   conversion does in C++.
//! - `ReadbackBufferShadowTracker::Buffer::map_readback_shm` returns a
//!   [`gpu::command_buffer::client::readback_buffer_shadow_tracker::MappedSpan`]
//!   that gives bytes through `read` and `write`, not a raw span.
//! - `GLES2Interface::free_shared_memory` takes a `*mut c_void`. It is
//!   only passed on and never read.
//! - `GLES2Interface`'s copy methods take the origin type as the type
//!   parameter `Origin`, because Skia's `GrSurfaceOrigin` is in no crate.
//! - `CommandBufferService` owns its client and its transfer buffer manager
//!   as boxed trait objects. `TransferBufferManager` and
//!   `CommandBufferSharedState` are traits, since neither is in a crate.
//!   `SharedStateBuffer::write` is `CommandBufferSharedState::Write`.
//! - The scheduled flag is an `Rc<Cell<bool>>`, so `set_scheduled` takes
//!   `&self`. A handler that runs inside `flush` holds the flag from
//!   `scheduled_handle()` and unschedules the service from `DoCommands`, as
//!   the C++ test does with a pointer to the service.
//! - The parse slice size is a parameter (`with_slice_size`). The C++ code
//!   reads the feature `kIncreasedCmdBufferParseSlice` once, and that
//!   feature is only partly ported in `gpu-config-s1`.
//! - `CommandBufferService::flush` copies the bytes of each slice of the ring
//!   buffer before it calls the handler. If the bytes are not in the buffer
//!   (which cannot happen while the buffer has `num_entries` entries), the
//!   service reports `OutOfBounds`.
//! - `DisjointValueSync` is `#[repr(C)]` with an `AtomicU32`, which has the
//!   layout of `uint32_t`.
//! - The `GLES2ReturnDataType` enum is `#[repr(u32)]`. Use
//!   `GLES2ReturnDataType::from_u32` to read a stored value.
//! - `GLES2ReturnProgramInfo` has no flexible array member. Its
//!   `DESERIALIZED_BUFFER_OFFSET` is the offset of that array.
//! - `ChapsPlatform` gives the NSS calls. The `component_build` flag
//!   replaces `defined(COMPONENT_BUILD)`.

pub mod crypto;
pub mod gpu;
pub mod media;
