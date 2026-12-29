// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Shared headers of gpu/command_buffer/common and the client SharedImage code.
//!
//! Ported files:
//! - `gpu/command_buffer/common/mailbox.h` and `mailbox.cc`
//! - `gpu/command_buffer/common/sync_token.h` and `sync_token.cc`
//! - `gpu/command_buffer/common/shared_image_usage.h` and `.cc`
//! - `gpu/command_buffer/common/shared_image_info.h`
//! - `gpu/command_buffer/common/shared_image_capabilities.h` and `.cc`
//! - `gpu/ipc/common/gpu_memory_buffer_handle_info.h`
//! - `ui/gfx/buffer_usage_util.h` and `.cc`
//! - `gpu/command_buffer/client/internal/mappable_buffer.h`
//! - `gpu/command_buffer/client/client_shared_image.h` and `.cc` (the
//!   `client_shared_image` module, with the tests in its `tests` submodule)
//! - `gpu/command_buffer/common/shared_image_trace_utils.h` and `.cc`
//!   (`shared_image_trace_utils` module)
//!
//! `test_support` holds the fakes of the interfaces that `ClientSharedImage`
//! calls. It is public so that other crates can test with them.
//!
//! ## State
//!
//! Every function was compared with the C++.
//!
//! ## Not ported
//! - `MappableBufferSharedMemory` and `MappableBufferFactory` implementations
//!   for the real platform. Only the trait is here, and `test_support` has a
//!   stand-in.
//! - The `SkColorSpace` conversion of `ScopedMapping::GetSkPixmapForPlane`,
//!   because there is no Skia color space port in the workspace.
//! - The `SharedMemoryPool` parameter of the constructors. It is used only on
//!   Windows and Android.
//! - Windows, Android, Apple and Fuchsia code of `client_shared_image.cc`
//!   (texture targets, DXGI and pool handling). Those are other-system.
//! - Logging (`LOG` and `DLOG`), `DCHECK`s are `debug_assert!`s.
//! - The mojo serialization of `ExportedSharedImage` and `SharedImageExportResult`,
//!   which belongs to the mojom traits crate.
//!
//! ## Tests not ported
//! - Five `ExportedSharedImageMojoDeserialization_*` tests (`TextureTargetZero`,
//!   `EmptyBuffer`, `ZeroMailbox`, `DuplicateManagedSyncTokens` and
//!   `ValidManagedSyncTokens`) and `SharedImageExportResultMojoDeserialization`:
//!   they test mojom traits that are not in this crate.
//! - `ImportedDXGIImageWithoutPoolMapsOnlyPremapped`, which is for Windows.
//!
//! ## Differences from the C++
//! - Features are constants of `chromium_base::feature::Feature`. Each image
//!   keeps the `FeatureList` it was created with, and there are no globals. The
//!   static functions take the list as a parameter.
//! - `ClientSharedImage` is reference counted with `Rc`, and its state is in
//!   `RefCell`s. No borrow is held across a call to an interface or a callback.
//! - Failed `CHECK`s are `assert!`s, and the functions that can panic have a
//!   `# Panics` section.
//! - The C++ `ScopedMapping` holds a reference to the image. Here it holds the
//!   mappable buffer, so it does not borrow the image.
//! - `GetSharedImageGUIDForTracing` uses FNV-1a on the name, not the C++ hash.
//! - `Mailbox::generate` takes a `SecureRandom` source as a parameter, because
//!   the C++ `base::RandBytes` is not in the Rust base crate.
//! - `CommandBufferId` is a local stand-in for `base::IdTypeU64<CommandBuffer>`.
//! - `SharedImageInfo`'s checked constructor returns an error where the C++
//!   `CHECK_NE` would crash.
//! - `SyncToken::GetData` and `GetConstData` are pointers to the bytes of the
//!   struct in C++. Here `set_data` and `get_const_data` copy the bytes.
//! - `SetName` in `Mailbox` does not keep the C++ `DCHECK`.
//! - `SharedImageUsageSet` has no deleted overloads for a single usage: `has_all`
//!   and `has_any` take a set, so a single usage is passed with `.into()`.
//! - `CreateLabelForSharedImageUsage` does not keep its `DCHECK`; an empty label is
//!   returned for a set with no named usage.
pub mod buffer_usage_util;
pub mod client_shared_image;
pub mod gpu_memory_buffer_handle_info;
pub mod interfaces;
pub mod mailbox;
pub mod mappable_buffer;
pub mod shared_image_capabilities;
pub mod shared_image_info;
pub mod shared_image_trace_utils;
pub mod shared_image_usage;
pub mod sync_token;
pub mod test_support;
