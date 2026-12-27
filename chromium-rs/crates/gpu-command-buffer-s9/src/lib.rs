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
//! - `gpu/command_buffer/client/shared_image_interface.{h,cc}`:
//!   [`gpu::command_buffer::client::shared_image_interface`]. Complete for
//!   Linux and ChromeOS, with no unit test file of its own. The Windows and
//!   Fuchsia functions are not ported, see below.
//!
//! The files `gpu/command_buffer/client/client_test_helper.h` and
//! `gpu/command_buffer/service/transfer_buffer_manager.h` are in no crate. The
//! client tests use [`gpu::command_buffer::client::client_test_helper`], a fake
//! command buffer written for this crate.
//!
//! ## Not ported
//!
//! - `gpu/command_buffer/client/shared_image_interface.h` on Windows:
//!   `UpdateSharedImage` with a `D3DSharedFence`, and the `.cc` for it
//!   (`NOTIMPLEMENTED_LOG_ONCE`). The `D3DSharedFence` class is Windows only.
//! - `gpu/command_buffer/client/shared_image_interface.h` on Fuchsia:
//!   `RegisterSysmemBufferCollection`, which takes zircon handles.
//! - `gpu/command_buffer/client/shared_image_interface.cc`: the check that the
//!   format does not prefer an external sampler is compiled only for macOS and
//!   Windows, so it is not written. The `DLOG` lines are not written either.
//! - `GpuChannelLostObserver` is declared in `gpu/command_buffer/client/
//!   shared_image_interface.h` only. Its class is in
//!   `gpu/ipc/client/gpu_channel_observer.h`, which no crate has, so
//!   [`gpu::command_buffer::client::shared_image_interface::GpuChannelLostObserver`]
//!   has only the one pure virtual method of that class.
//! - The shared memory calls of `CreateSharedMemoryRegionFromSIInfo`
//!   (`UnsafeSharedMemoryRegion::Create` and `Map`) are the trait
//!   [`gpu::command_buffer::client::shared_image_interface::SharedMemoryFactory`].
//!   The base of `chromium-base` has no such function.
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
//! - `SharedImageInterface` is a trait, and its overloads have distinct
//!   names: the name ends with the parameter that the overload adds, as in
//!   `create_shared_image_without_pool` or `create_shared_image_from_pixels`.
//!   The class has no base data of its own in Rust. Each implementation embeds
//!   a [`gpu::command_buffer::client::shared_image_interface::SharedImageInterfaceBase`], which holds the
//!   [`gpu::command_buffer::client::shared_image_interface::SharedImageInterfaceHolder`] and is made with `Rc::new_cyclic`.
//! - `SharedImageInterface::Release` is [`gpu::command_buffer::client::shared_image_interface::release`], which drops an `Rc`. The
//!   holder keeps a `Weak` reference, and the drop of the base forgets the
//!   interface, as `OnDestroy` does. The holder has no lock, because the
//!   objects of this crate are used on one thread.
//! - A default body that is `NOTREACHED()` in C++ panics here with
//!   `unreachable!`, and its `# Panics` section says so.
//! - `CreateSharedMemoryRegionFromSIInfo` returns the mapping and the handle,
//!   where the C++ has two output parameters. `TerminateBecauseOutOfMemory`
//!   is a panic.
//! - The template `VerifySyncTokens` is the provided methods `verify_sync_tokens`
//!   and `verify_sync_tokens_with` (the second takes a projection). Both have
//!   `where Self: Sized`, so the trait stays usable as a `dyn` object.
//! - `ClientSharedImage` of `gpu-command-buffer-client-s1` takes its own
//!   smaller `SharedImageInterface` trait. This trait is not connected to it:
//!   no adapter is written, so an image made by this trait cannot yet use
//!   the client code of that crate.

pub mod crypto;
pub mod gpu;
pub mod media;
