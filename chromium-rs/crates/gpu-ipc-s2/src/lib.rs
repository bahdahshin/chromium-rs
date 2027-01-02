// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files from Chromium's `gpu/ipc/common` and `gpu/ipc/host`.
//!
//! C++ files covered:
//!
//! - `gpu/ipc/common/gpu_peak_memory.h`: [`gpu_peak_memory`].
//! - `gpu/ipc/common/memory_stats.h` and `.cc`: [`memory_stats`].
//! - `gpu/ipc/common/vulkan_info_mojom_traits.h`: [`vulkan_info_mojom_traits`].
//! - `gpu/ipc/host/shader_cache_metrics.h` and `.cc`: [`shader_cache_metrics`].
//! - `gpu/ipc/host/gpu_disk_cache.h` and `.cc`: [`gpu_disk_cache`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in these files is left out. Three things are outside the crate:
//!
//! - The disk cache backend. [`gpu_disk_cache::GpuDiskCacheEnv`] creates it, as
//!   a `net_http_s4::disk_cache::Backend`. The caller supplies the environment,
//!   with the command line, the feature list, the histograms and the posting of
//!   best effort tasks.
//! - The logging of `LOG(ERROR)` messages. No message is written.
//! - The thread checks of `THREAD_CHECKER`. Everything runs on one thread.
//!
//! ## Tests not ported
//!
//! These tests of `gpu/ipc/host/gpu_disk_cache_unittest.cc` are not ported:
//!
//! - `ShaderDiskCacheBackendExperimentDisabledDoesNotWipe`,
//!   `ShaderDiskCacheBackendExperimentDefaultWipesOnce`,
//!   `ShaderDiskCacheBackendExperimentSimpleWipesOnce` and
//!   `ShaderDiskCacheBackendExperimentWipesExistingSimpleCacheOnce`. They write
//!   real cache files and check that the wipe of the experiment happens once.
//!   That wipe is in the backend classes that the factory creates:
//!   `disk_cache::BackendImpl` (`net/disk_cache/blockfile/backend_impl.cc`) and
//!   `disk_cache::SimpleBackendImpl` (`net/disk_cache/simple/simple_backend_impl.cc`).
//!   Neither file is in a slice, and this crate has only the trait `Backend`. A
//!   fake backend would have to do the wipe itself, so the tests would prove
//!   nothing. The backend type that the experiment selects is passed to the
//!   environment, which the tests of this crate can see.
//! - `RecordsDiskSizeWhenCacheIsCreated`, `RecordsDiskSizeOncePerPath` and
//!   `RecordsDiskSizeForReservedHandles`. They are compiled only with
//!   `BUILDFLAG(IS_WIN)`.
//!
//! All other tests are ported in `gpu_disk_cache_tests`, with a fake backend that
//! keeps its entries in memory. Its callbacks run later, as tasks, and its open
//! and create calls return their results at once. `gpu_disk_cache_unittest.cc`
//! has no test for `gpu/ipc/common`.
//!
//! ## Differences from the C++
//!
//! - The size of a shader cache is recorded in a task that runs later on the
//!   caller's sequence, not on a thread pool. The histograms are not `Send`.
//! - A blob that is longer than `i32::MAX` bytes is not cached. The C++ passes
//!   its length as an `int`.
//! - An entry whose data size is negative is written again, with its new blob.
//!   A size that is not a valid buffer size closes that entry and leaves it out of
//!   the read; the iteration goes on.
//! - A `CHECK` of the C++ is a panic here, with a `# Panics` note: a reserved
//!   handle that is not reserved, a clear of a path without a handle, a cache that
//!   is initialized twice, and a cache destroyed while its available callback is
//!   pending.
//! - `GpuDiskCache::clear` returns `ERR_FAILED` and drops its callback when there
//!   is no backend. Entries without a backend fail with `ERR_FAILED`, and a read
//!   without an iterator is finished.
//! - An entry whose operation completes at once, while it is being started, stays
//!   in the cache's entry map, because the entry is inserted after it starts, as in
//!   the C++. A later `set_cache_complete_callback` then waits for it, and its
//!   callback is not run.
//! - A negative error from the iterator other than `ERR_FAILED` is returned with
//!   the operation in the same state. The steps of the read helper then run again
//!   with that error, and `on_op_complete` does not return.
//! - The size of a shader cache is recorded with `Histograms::record`, which keeps
//!   each sample as it is. The bucket layout of the C++ histogram (100 buckets from
//!   1 KB to 64 GB) is not applied, so a size of 64 GB or more is not put in an
//!   overflow bucket.
//! - `GpuDiskCacheFactory::clear_by_path` is not virtual. The entries and read
//!   helpers hold `Weak` references to their cache, so that destroying the cache
//!   abandons their operations, as the C++ raw pointers do.
//! - `VideoMemoryUsageStats::process_map` is keyed by `i32`, the size of
//!   `base::ProcessId`.
//! - The `Read` functions of the mojom traits receive decoded values, so they
//!   cannot fail. Values that the mojom layer has not decoded are not read here.

pub mod gpu_disk_cache;
#[cfg(test)]
mod gpu_disk_cache_tests;
pub mod gpu_peak_memory;
pub mod memory_stats;
pub mod shader_cache_metrics;
pub mod vulkan_info_mojom_traits;
