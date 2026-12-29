// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the GPU command buffer client and service helpers, and of
//! their small Linux helpers.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - gpu/command_buffer/client/client_context_state.h and .cc, with
//!   client_context_state_autogen.h and client_context_state_impl_autogen.h
//! - gpu/command_buffer/client/share_group.h and .cc
//! - gpu/command_buffer/client/vertex_array_object_manager.h and .cc
//! - gpu/command_buffer/service/service_utils.h and .cc
//! - gpu/ipc/common/gpu_disk_cache_type.h and .cc
//! - ui/base/glib/scoped_gobject.h
//! - ui/base/glib/scoped_gsignal.h and .cc
//! - ui/events/types/event_type.h
//! - ui/gfx/linux/drm_util_linux.h and .cc
//!
//! ## Not ported
//!
//! - Logging (`LOG`, `DLOG`, `NOTREACHED`). `NOTREACHED` in
//!   `GetSharedImageFormatFromFourCCFormat` becomes `None`.
//! - The implicit conversion `ScopedGObject::operator T*`: Rust has no implicit
//!   conversions. `ScopedGObject::get` returns the object.
//! - Code that compiles only for Android, Windows or Fuchsia.
//! - GLib: it is not in the tree. It is a trait, `GObjectOps` and
//!   `GSignalOps`, that the caller implements.
//! - The GL enum values are written out and are not checked against `gl2.h`,
//!   which is not on this system. The DRM fourcc codes were checked against
//!   `/usr/include/drm/drm_fourcc.h`.
//! - `GLES2Implementation` and `ContextGroup`: they are not ported. Their
//!   members that the share group and the GL context attributes need are
//!   traits, `ShareGroupGl` and `ContextGroupInfo`.
//! - `IsUsingVulkan` and the Vulkan feature: they are in ui/gl gl_switches.cc,
//!   which is not ported. Callers pass `VulkanFeatures` instead.
//! - `base::MemoryLimit` and `base::MemoryPressureLevel`: no crate has them,
//!   so `memory_limit` ports them locally.
//! - `base::IdType`: each handle type is a newtype over `i32`.
//! - `base::EnumSet`: `EventTypeSet` is a `BTreeSet<EventType>`.
//!
//! ## Tests not ported
//!
//! None. All the C++ TESTs of the slice are ported:
//! vertex_array_object_manager_unittest.cc (5), service_utils_unittest.cc (4)
//! and ui/base/glib/scoped_gsignal_unittest.cc (9). The Android-only branch
//! of the shader cache limit is not tested here, because it does not compile
//! on Linux.
//!
//! ## Differences from the C++
//!
//! - `RefCountedThreadSafe` is not a type here. A caller that shares a
//!   `ShareGroup` uses `Arc`, as the C++ callers use `RefCountedThreadSafe`.
//! - `SetProgramInfoManagerForTesting` is `set_program_info_manager_for_testing`,
//!   which needs `&mut self`, so the share group must not be shared when it is
//!   called.
//! - `RoundUpToMultipleOf4` is `round_up_to_multiple_of_4`, for `u32` only. It
//!   is not used by any caller.
//! - The C++ CHECK in `ScopedGObject::Ref` has `NotFatalUntil::M163`, so before
//!   that milestone it only dumps. The port does not panic there.
//! - A C++ member pointer that is called on a delete or bind becomes a
//!   function with `&mut G` as the first argument, where `G` is the
//!   `ShareGroupGl` implementation.
//! - Output parameters become return values, as `Option` or a tuple.
//! - Raw pointers become `usize`, which is never dereferenced.
//! - A `(count, pointer)` pair becomes a slice.
//! - `base::StringToUint` writes the digits it parsed before the first bad
//!   character, and `get_uint_from_switch` keeps that behaviour.
//! - The program cache size is `u32` in C++ and `usize` here. It is multiplied
//!   with `wrapping_mul`, and only when the switch parses.
//! - The C++ `std::get` on `std::monostate` throws. `get_handle_value` returns
//!   `None` instead.
//! - `GetHandleType` on `std::monostate` runs a debug assertion, as the C++
//!   DCHECK does, and returns `DawnGraphite`.
//! - The C ABI thunks `OnSignalEmittedThunk` and `OnDisconnectedThunk` are not
//!   ported, because this crate has no unsafe code. The closures that
//!   `SignalImpl::new` passes to `GSignalOps::g_cclosure_new` do their work. The
//!   `GSignalOps` implementation turns them into GLib callbacks.
//! - `ScopedGSignal` handlers take only the sender. GLib passes the signal's
//!   other arguments with the C ABI, which this port does not forward.
//!
pub mod client_context_state;
pub mod drm_util_linux;
pub mod event_type;
pub mod gl_enums;
pub mod glib;
pub mod gpu_disk_cache_type;
pub mod memory_limit;
pub mod service_utils;
pub mod share_group;
pub mod vertex_array_object_manager;
