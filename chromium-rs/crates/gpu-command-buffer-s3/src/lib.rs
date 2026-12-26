// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of `gpu/command_buffer/common` and
//! `gpu/command_buffer/service` in this slice.
//!
//! ## State
//!
//! This crate has not been accepted, because the path for a missing fence and
//! five C++ tests of the fence manager are not covered.
//!
//! ## Files
//!
//! - `gpu/command_buffer/common/capabilities.h` and `.cc`: [`capabilities`]
//! - `gpu/command_buffer/client/webgpu_export.h`: export macro, not ported
//! - `gpu/command_buffer/common/common_cmd_format.h`: [`common_cmd_format`]
//! - `gpu/command_buffer/common/context_creation_attribs.h` and `.cc`:
//!   [`context_creation_attribs`]
//! - `gpu/command_buffer/common/debug_marker_manager.h` and `.cc`:
//!   [`debug_marker_manager`]
//! - `gpu/command_buffer/common/gl2_types.h`: [`gl2_types`]
//! - `gpu/command_buffer/common/gles2_utils_export.h`,
//!   `gpu/command_buffer/common/gpu_command_buffer_common_export.h` and
//!   `gpu/command_buffer/service/gpu_command_buffer_service_export.h`: export
//!   macros, not ported
//! - `gpu/command_buffer/common/gpu_memory_allocation.h`:
//!   [`gpu_memory_allocation`]
//! - `gpu/command_buffer/common/id_allocator.h` and `.cc`: [`id_allocator`]
//! - `gpu/command_buffer/common/raster_cmd_enums.h`: [`raster_cmd_enums`]
//! - `gpu/command_buffer/common/scheduling_priority.h` and `.cc`:
//!   [`scheduling_priority`]
//! - `gpu/command_buffer/common/shared_image_pool_id.h` and `.cc`:
//!   [`shared_image_pool_id`]
//! - `gpu/command_buffer/common/shm_count.h` and `.cc`: [`shm_count`]
//! - `gpu/command_buffer/common/skia_utils.h` and `.cc`: [`skia_utils`]
//! - `gpu/command_buffer/common/swap_buffers_complete_params.h` and `.cc`:
//!   [`swap_buffers_complete_params`]
//! - `gpu/command_buffer/common/thread_local.h`: [`thread_local`]
//! - `gpu/command_buffer/common/webgpu_cmd_enums.h`: [`webgpu_cmd_enums`]
//! - `gpu/command_buffer/service/async_api_interface.h`:
//!   [`async_api_interface`]
//! - `gpu/command_buffer/service/client_service_map.h`:
//!   [`client_service_map`]
//! - `gpu/command_buffer/service/dawn_wire_server.h` and `.cc`:
//!   [`dawn_wire_server`]
//! - `gpu/command_buffer/service/decoder_context.h`: [`decoder_context`]
//! - `gpu/command_buffer/service/framebuffer_completeness_cache.h` and `.cc`:
//!   [`framebuffer_completeness_cache`]
//! - `gpu/command_buffer/service/gl_context_virtual_delegate.h`:
//!   [`gl_context_virtual_delegate`]
//! - `gpu/command_buffer/service/gpu_fence_manager.h` and `.cc`:
//!   [`gpu_fence_manager`]
//! - `gpu/command_buffer/service/gpu_switches.h` and `.cc`: [`gpu_switches`]
//! - `gpu/command_buffer/service/shared_image/d3d_access_object.h`: Windows
//!   only (`D3DAccessObject` uses the WRL and D3D types), not ported
//!
//! ## Not ported
//!
//! - `D3DAccessObject` in `d3d_access_object.h`: Windows only.
//! - `GpuFenceManager::CreateGpuFence` and `GpuFenceManager::GpuFenceServerWait`
//!   return false when the C++ GL fence is null. `ui-gl-s3` returns a box, so
//!   the false branch is missing. See the differences below.
//! - The export macros (`*_EXPORT`): they expand to nothing without
//!   `COMPONENT_BUILD`, and Rust has no DLL symbols.
//! - `gpu::gles2::ContextState`, `gpu::QueryManager`, the GLES2 decoder
//!   classes, `FeatureInfo`, `ContextGroup`, `ErrorState`, `Texture` and
//!   `Outputter`: these are not ported yet. The traits [`decoder_context`] and
//!   [`gl_context_virtual_delegate`] take them as associated types.
//! - Dawn (`dawn::wire::WireServer` and its descriptor): the trait
//!   [`dawn_wire_server::WireServer`] stands for it, and the caller builds it.
//! - Skia (`GrDirectContext`, `SkTraceMemoryDump`) and the tracing
//!   `ProcessMemoryDump`: traits in [`skia_utils`] stand for them.
//! - Shared memory mapping: `chromium-base` has regions but no mapping, so the
//!   caller maps a region and passes it as a [`shm_count::CountMapping`].
//! - Thread-local values are kept as `usize`, not as raw pointers.
//! - `gfx::SwapResponse` default values: the C++ leaves the members
//!   uninitialized, so the Rust default is a `SWAP_ACK` with id 0.
//! - Logging (`LOG`, `DLOG`) and tracing are not ported.
//!
//! ## Tests not ported
//!
//! - None of the C++ unit tests of the slice are left out. The four test files
//!   are `debug_marker_manager_unittest.cc`, `shm_count_unittest.cc`,
//!   `client_service_map_unittest.cc` and `gpu_fence_manager_unittest.cc`.
//!   The fence tests use a fake GL fence instead of the mocked EGL calls, and
//!   they check the same descriptor values. The smart handle tests turn the
//!   feature on instead of skipping when it is off.
//!
//! ## Differences from the C++
//!
//! - `shm_count`: the Increment and Decrement functions are not virtual. Tests
//!   use a fake mapping instead of a subclass.
//! - `client_service_map`: the output parameters are `Option<&mut _>` or
//!   `&mut _`, as in C++. The invalid service id is returned by value.
//! - `common_cmd_format`: `SizedResult::GetData` returns the bytes after the
//!   header, given the buffer. `SetNumResults` panics on overflow, like
//!   `ValueOrDie`.
//! - `gpu_fence_manager`: `CreateGpuFence` takes a GL fence environment, as
//!   the C++ creates the fence from the current GL context. The C++ returns
//!   false when `GLFence::CreateForGpuFence()` or
//!   `GLFence::CreateFromGpuFenceHandle()` gives a null pointer. The Rust
//!   `ui-gl-s3` constructors return a box, so that failure cannot happen here,
//!   and `CreateGpuFence` and `GpuFenceServerWait` never take that branch.
//! - `skia_utils`: the number parser for the backing object id is best
//!   effort, as `base::StringToUint` is: a plus sign is accepted, a minus sign
//!   gives 0, and the result is kept when the C++ ignores it. Get-or-create of
//!   an allocator dump is a method of
//!   `ProcessMemoryDump`. The tracing process id is a method too.
//! - `swap_buffers_complete_params`: the default trace id is -1.
//! - `thread_local`: keys are never reused. Freeing a key only removes the
//!   value of the calling thread.
//! - `shared_image_pool_id`: the empty id is the zero token.

pub mod async_api_interface;
pub mod capabilities;
pub mod client_service_map;
pub mod common_cmd_format;
pub mod context_creation_attribs;
pub mod dawn_wire_server;
pub mod debug_marker_manager;
pub mod decoder_context;
pub mod framebuffer_completeness_cache;
pub mod gl2_types;
pub mod gl_context_virtual_delegate;
pub mod gpu_fence_manager;
pub mod gpu_memory_allocation;
pub mod gpu_switches;
pub mod id_allocator;
pub mod raster_cmd_enums;
pub mod scheduling_priority;
pub mod shared_image_pool_id;
pub mod shm_count;
pub mod skia_utils;
pub mod swap_buffers_complete_params;
pub mod thread_local;
pub mod webgpu_cmd_enums;
