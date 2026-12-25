// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files: `gpu/vulkan/semaphore_handle.h` and `.cc`,
//! `gpu/vulkan/vulkan_info.h` and `.cc`, `gpu/vulkan/vulkan_ycbcr_info.h` and
//! `.cc`, `gpu/ipc/common/surface_handle.h`, and the headers and sources listed in
//! [`PORTED.tsv`](../PORTED.tsv) for the rest of this slice.
//!
//! The Vulkan driver is one trait, [`vk::VulkanDriver`]. It has the `vk*` and
//! `vma*` calls that the files of this crate make. Its structs are plain Rust
//! structs. A `pNext` chain is a list of enum values. The production driver,
//! which loads the Vulkan loader, is not part of this crate. The tests use
//! [`fake_driver::FakeDriver`], which records the calls.
//!
//! ## Not ported
//!
//! - `gpu/vulkan/vulkan_allocation_callbacks.h`: the C allocation callbacks need
//!   raw pointers. Only the settings are kept, and the instance has no callbacks.
//! - `gpu/vulkan/skia_vk_memory_allocator_impl.h`: the overrides of Skia's
//!   `VulkanMemoryAllocator` interface, which is not ported.
//! - `gpu/vulkan/vulkan_device_queue.cc`: `InitializeFromANGLE` and
//!   `CreateVulkanDeviceQueue`, which need the ANGLE query functions of `ui/gl`.
//!   `InitializeForCompositorGpuThread` needs the per-queue lock map and
//!   `VulkanQueueLock`. `CreateCommandPool` needs `VulkanCommandPool`. The
//!   memory dump provider and the Android memory metric need tracing and
//!   `base::android`.
//! - `gpu/vulkan/vulkan_util.cc`: `CheckVulkanCompatibilities` needs `GPUInfo`,
//!   the `VulkanFromANGLE` feature and the compatibility table. The UMA
//!   histograms are not ported, so the hooks that record a sample are not
//!   ported either.
//! - `gpu/vulkan/vulkan_memory.h`: `device_queue()`, which would need a reference
//!   to the device queue. The memory takes the device queue as a parameter.
//! - `gpu/vulkan/vulkan_image.h`: `GetMemoryHandle` is Windows only and
//!   `GetMemoryZirconHandle` is Fuchsia only. `device_queue()` would need a
//!   reference to the device queue, as for the memory.
//! - `gpu/vulkan/vulkan_image.cc`: `CreateFromGpuMemoryBufferHandle`, which
//!   needs `InitializeFromGpuMemoryBufferHandle` from the platform files.
//! - `gpu/vulkan/vulkan_image.h`: `set_native_pixmap` and `native_pixmap`. The
//!   `NativePixmap` trait leaves its overlay type to the implementer, and no
//!   type is named in this slice.
//! - `gpu/vulkan/vulkan_implementation.h`: `CreateViewSurface` (needs
//!   `VulkanSurface`), `CanImportGpuMemoryBuffer` and
//!   `CreateImageFromGpuMemoryHandle` (need the GPU memory buffer types, which
//!   this crate does not depend on). `GetSamplerYcbcrConversionInfo` is Android
//!   only and `RegisterSysmemBufferCollection` is Fuchsia only. The other
//!   methods are declared in the trait, and the platforms implement them.
//! - `gpu/vulkan/vulkan_implementation.cc`: `ImportSemaphoreHandle` and
//!   `GetSemaphoreHandle` need the POSIX utility file, which is not in this
//!   slice.
//! - `gpu/vulkan/vulkan_instance.h`: the instance is created through the loader.
//!   It holds what the loader reported and gives it to the device queue.
//! - `gpu/vulkan/vulkan_ycbcr_info.cc`: `AsValueInto` is tracing.
//! - `gpu/vulkan/vulkan_memory.h`, `vulkan_image.h`: the POSIX export functions
//!   are in the methods `get_memory_fd`, which take the device queue as a
//!   parameter. The C++ default handle type is passed explicitly.
//!
//! ## Tests not ported
//!
//! - `gpu/vulkan/vulkan_allocation_callbacks_unittest.cc`: needs the C allocation
//!   callbacks.
//!
//! ## Differences from the C++
//!
//! - The device queue, fence helper, images and memories take the device queue
//!   as a parameter, where the C++ keeps a pointer to it.
//! - The fence helper's cleanup tasks take the device queue and a `device_lost`
//!   flag. The C++ `CHECK` on the result of `vkQueueWaitIdle` is not reproduced:
//!   any result other than success or device lost runs the tasks as if the device
//!   was not lost.
//! - The instance is passed to `VulkanDeviceQueue::initialize` instead of being
//!   kept by the queue. The instance's Skia feature hooks take `&self`.
//! - The GPU info of `Initialize` is used only for its presence, as on Linux.
//! - `Initialize` does not bind the function pointers, since the driver is the
//!   trait. It does not set the crash keys through the crash reporter, but
//!   through [`vk::VulkanDriver::set_crash_key`].
//! - The extension names are owned strings in a `BTreeSet`, not a `gfx::ExtensionSet`.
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

pub mod fake_driver;
pub mod semaphore_handle;
pub mod skia_vk_memory_allocator_impl;
pub mod surface_handle;
pub mod vk;
pub mod vma_wrapper;
pub mod vulkan_allocation_callbacks;
pub mod vulkan_device_queue;
pub mod vulkan_fence_helper;
pub mod vulkan_image;
pub mod vulkan_implementation;
pub mod vulkan_info;
pub mod vulkan_instance;
pub mod vulkan_memory;
pub mod vulkan_util;
pub mod vulkan_ycbcr_info;
