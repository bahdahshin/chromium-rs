// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of two groups of files from Chromium's
//! `gpu/command_buffer/service/shared_image` and `net/disk_cache/simple`.
//!
//! - [`shared_image_format_service_utils`] ports
//!   `gpu/command_buffer/service/shared_image/shared_image_format_service_utils.h`
//!   and `.cc`. It maps a `SharedImageFormat` to the GL, Vulkan, Dawn and Skia
//!   Graphite equivalents.
//! - [`simple_index_file`] ports `net/disk_cache/simple/simple_index_file.h` and
//!   `.cc`, the on-disk index of the simple disk cache. [`simple_index`] holds
//!   the `EntryMetadata` and enum types that the index file uses, from
//!   `net/disk_cache/simple/simple_index.h`.
//!
//! The unit test `net/disk_cache/simple/simple_index_file_unittest.cc` is ported
//! as tests in [`simple_index_file`]. The other tests of the file are listed below.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `SimpleBackendImpl`, `SimpleSynchronousEntry` and the rest of
//!   `simple_index.h` (the `SimpleIndex` class). The index file only needs the
//!   types above, so they are ported, but not the class itself.
//! - The headers `gles2/feature_info.h`, `gles2_cmd_validation.h` and
//!   `skia_utils.h` are not in the source tree. [`shared_image_format_service_utils::FeatureInfo`]
//!   and [`shared_image_format_service_utils::VulkanYcbcrConversionFactory`] are
//!   traits that the caller implements in their place.
//! - The Windows-only `ToDXGIFormat` (`other-system Windows`).
//! - The Vulkan, Dawn and Skia Graphite headers are not in the source tree.
//!   [`shared_image_format_service_utils::skia`] and
//!   [`shared_image_format_service_utils::wgpu`] hold the fields that this
//!   code uses. Their values are not compared with the C++ headers.
//!
//! ## Tests not ported
//!
//! - `SimpleIndexFileTest.SimpleCacheUpgrade`. It creates a `SimpleBackendImpl`,
//!   waits for the index to flush when it is destroyed, and checks the
//!   `BackendCleanupTracker`. The backend is not in any slice, so the test
//!   cannot run here.
//!
//! ## Differences from the C++
//!
//! - `SimpleIndexFile` takes a `WorkerPool` trait in place of the global
//!   `base::ThreadPool`. Its `create_sequenced_task_runner` replaces
//!   `base::ThreadPool::CreateSequencedTaskRunner`.
//! - `LoadIndexEntries` runs the load on the worker task. The reply runs on the
//!   cache runner, and the result is written to an `Rc<RefCell<_>>` that the
//!   caller owns, since Rust has no raw out pointer here.
//! - Histograms are passed explicitly as `chromium_base::metrics::Histograms`,
//!   not through a global. `IndexRestoreTime` is recorded in milliseconds from
//!   `std::time::Instant`.
//! - `EntryMetadata` is a C++ union of the last-used time and the trailer
//!   prefetch size. It is one `u32` field, and the accessors read it as the
//!   C++ does.
//! - `IndexWriteToDiskReason` is stored raw in `IndexMetadata`, and `reason()`
//!   maps an unknown value to `IndexWriteToDiskReason::Max`. C++ stores the
//!   enum directly.
//! - `WriteToDisk`'s histogram is recorded under the index cache type, as in the
//!   C++ code.
//! - The `pickle` wrapper class `SimpleIndexPickle` is not needed. Its header
//!   check is done inline in `deserialize`, and the pickle is
//!   `chromium_base::pickle::Pickle` used directly.
//! - In the shared image file, the ChromeOS branch of `IsSizeForBufferHandleValid`
//!   is in `is_size_for_buffer_handle_valid_for_os`. The public function calls it
//!   with `false` for the Linux build that this crate targets.
//! - Build flags (`ENABLE_VULKAN`, `SKIA_USE_DAWN`, `SKIA_USE_GRAPHITE_VULKAN`)
//!   are not switches here. Those branches are always compiled.
//! - `CHECK` is `assert!` and `DCHECK` is `debug_assert!`. `NOTREACHED` returns
//!   `GL_ZERO`, `Undefined` or the `Invalid` texture info, as documented on each
//!   function.
//! - The GL enum values are checked against the table in `ui-gl-s1`. The
//!   unsuffixed `GL_R16F` and `GL_RGBA16F` are not in that table. They have the
//!   same values as `GL_R16F_EXT` and `GL_RGBA16F_EXT`, which are.
//! - The Vulkan `VkFormat` and usage values are typed from the Vulkan
//!   specification. The `wgpu` `TextureUsage` bits are typed from the WebGPU
//!   specification. Neither was compared with the headers, which are not in
//!   the source tree.

pub mod shared_image_format_service_utils;
pub mod simple_index;
pub mod simple_index_file;
