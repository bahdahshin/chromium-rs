// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files: `gpu/vulkan/semaphore_handle.h` and `.cc`,
//! `gpu/vulkan/vulkan_info.h` and `.cc`, `gpu/vulkan/vulkan_ycbcr_info.h` and
//! `.cc`, `gpu/ipc/common/surface_handle.h`, and the headers and sources listed in
//! [`PORTED.tsv`](../PORTED.tsv) for the rest of this slice.
//!
//! The Vulkan driver calls are not ported. The declarations that the code uses
//! are in [`vk`]. Vulkan handles are plain numbers.
//!
//! ## Not ported
//!
//! - `gpu/vulkan/vma_wrapper.h`, `gpu/vulkan/skia_vk_memory_allocator_impl.h`:
//!   the VMA library and Skia's memory allocator interface.
//! - `gpu/vulkan/vulkan_allocation_callbacks.h`: raw C allocation callbacks need
//!   unsafe code.
//! - `gpu/vulkan/vulkan_instance.h`, `gpu/vulkan/vulkan_device_queue.h` and
//!   `.cc`, `gpu/vulkan/vulkan_memory.h`, `gpu/vulkan/vulkan_fence_helper.h` and
//!   `.cc`: they make Vulkan driver calls through the device queue. Not ported
//!   yet.
//! - `gpu/vulkan/vulkan_util.h` and `.cc`: only the functions that do not call
//!   the driver are in [`vulkan_util`]: `MakeVulkanPhysicalDeviceProperties`,
//!   `VkVersionToString` and the two image layout conversions. The submit,
//!   semaphore, query and hook functions, `CheckVulkanCompatibilities` (which
//!   needs `GPUInfo`) and the UMA emitters are not ported.
//! - `SemaphoreHandle::SemaphoreHandle(GpuFenceHandle)`: calls
//!   `GpuFenceHandle::Release`, which is in `gpu_fence_handle.cc`, not ported.
//! - `VulkanYCbCrInfo::AsValueInto`: tracing.
//!
//! ## Tests not ported
//!
//! - `gpu/vulkan/vulkan_allocation_callbacks_unittest.cc`: needs the allocation
//!   callbacks, which are not ported.
//! - `gpu/vulkan/vulkan_fence_helper_unittest.cc`: needs the fence helper, which is
//!   not ported.
//!
//! The C++ has no unit tests for the other files. Tests in this crate for those
//! files check the behaviour read from the C++.
//!
//! ## Differences from the C++
//!
//! - `SemaphoreHandle` holds an `Option<OwnedFd>`. An empty handle is `None`, and
//!   `take_handle` leaves `None` behind. When a semaphore of the sync file type is
//!   turned into a GPU fence, an empty handle leaves the fence null. The C++ would
//!   adopt the invalid descriptor instead.
//! - `SemaphoreHandle::duplicate` uses `try_clone`, which sets close-on-exec. The
//!   C++ uses `dup`.
//! - The C++ `VulkanInfo` assignment is `Clone::clone_from`. Self-assignment cannot
//!   happen in safe Rust.
//! - The C++ `VulkanYCbCrInfo` constructor is `new_vulkan_ycbcr_info`. The struct is
//!   the mojom type from `chromium-mojom`.
//! - Logging is left out.

pub mod semaphore_handle;
pub mod surface_handle;
pub mod vk;
pub mod vulkan_info;
pub mod vulkan_util;
pub mod vulkan_ycbcr_info;
