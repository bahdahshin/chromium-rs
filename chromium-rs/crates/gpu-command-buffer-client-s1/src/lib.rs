// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Shared headers of gpu/command_buffer/common and the client SharedImage code.
//!
//! Ported files so far:
//! - `gpu/command_buffer/common/mailbox.h` and `mailbox.cc`
//! - `gpu/command_buffer/common/sync_token.h` and `sync_token.cc`
//! - `gpu/command_buffer/common/shared_image_usage.h` and `.cc`
//! - `gpu/command_buffer/common/shared_image_info.h`
//! - `gpu/command_buffer/common/shared_image_capabilities.h` and `.cc`
//! - `gpu/ipc/common/gpu_memory_buffer_handle_info.h`
//! - `ui/gfx/buffer_usage_util.h` and `.cc`
//! - `gpu/command_buffer/client/internal/mappable_buffer.h`
//! - `gpu/command_buffer/client/client_shared_image.h` and `.cc`, only the
//!   `SharedImageExportResult` part (`client_shared_image` module)
//!
//! ## State
//!
//! This crate has not been accepted. Nobody has compared it with the C++, and
//! `ClientSharedImage`, which is most of the code, is missing.
//!
//! ## Not ported
//! - `gpu/command_buffer/client/client_shared_image.h` and `.cc`: the
//!   `ClientSharedImage` class, `ScopedMapping`, `ExportedSharedImage`,
//!   `SharedImageTexture`, `SharedImageFenceHelper` and the scoped accesses.
//!   They need the SharedImageInterface, GLES2, raster and WebGPU traits, which
//!   are not written yet. The file is not complete.
//! - `SyncToken::GetData` and `SyncToken::GetConstData` return pointers into the
//!   struct's memory. Safe Rust has no such view.
//! - `MappableBuffer::SetUsePreMappedMemory` and the other Windows-only parts.
//!
//! ## Tests not ported
//! - `gpu/command_buffer/client/client_shared_image_unittest.cc`: not yet ported,
//!   since the class it tests is not ported.
//!
//! ## Differences from the C++
//! - `Mailbox::Generate` takes a `SecureRandom` source as a parameter, because
//!   the C++ `base::RandBytes` is not in the Rust base crate.
//! - `CommandBufferId` is a local stand-in for `base::IdTypeU64<CommandBuffer>`.
//! - `SharedImageInfo`'s checked constructor returns an error where the C++
//!   `CHECK_NE` would crash.
//! - `SyncToken` and the copy of `GpuMemoryBufferHandleInfo` use the Rust types.
//! - `SetName` in `Mailbox` does not keep the C++ `DCHECK`.
//! - `SharedImageUsageSet` has no deleted overloads for a single usage: `has_all`
//!   and `has_any` take a set, so a single usage is passed with `.into()`.
//! - `CreateLabelForSharedImageUsage` does not keep its `DCHECK`; an empty label is
//!   returned for a set with no named usage.
pub mod buffer_usage_util;
pub mod client_shared_image;
pub mod gpu_memory_buffer_handle_info;
pub mod mailbox;
pub mod mappable_buffer;
pub mod shared_image_capabilities;
pub mod shared_image_info;
pub mod shared_image_usage;
pub mod sync_token;
