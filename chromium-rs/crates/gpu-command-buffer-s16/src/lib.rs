// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of files of Chromium's `gpu/command_buffer/client` and
//! `gpu/command_buffer/service`.
//!
//! C++ files covered:
//! - `gpu/command_buffer/service/value_validator.h`, in [`value_validator`].
//!   Complete, with a unit test module written from the C++ code (the C++
//!   file has no unit test).
//! - `gpu/command_buffer/client/shared_image_pool.h` and `.cc`, in
//!   [`shared_image_pool`]. Ported, with the reclaim timer on a
//!   `chromium_base::task::TaskQueue`, and the memory dump through
//!   [`shared_image_pool::ClientImageMemoryDump`].
//! - `gpu/command_buffer/service/blocking_sequence_runner.h` and `.cc`, in
//!   [`blocking_sequence_runner`]. Ported without `RunAllTasks`.
//! - `gpu/command_buffer/service/dawn_caching_interface.h` and `.cc`, in
//!   [`dawn_caching_interface`]. Ported without the Dawn C callback converters
//!   and the memory dump registration.
//! - `gpu/command_buffer/service/gr_shader_cache.h` and `.cc`, in
//!   [`gr_shader_cache`]. Ported without the memory dump registration of the
//!   C++.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//! - `blocking_sequence_runner.cc`: `RunAllTasks`, and the lock accessor of
//!   the header. They wait on the first wait fence of the task graph sequence
//!   (its sync token and order number). `gpu-command-buffer-s11` does not
//!   expose that fence: its `WaitFence` is private, and
//!   `Sequence::wait_fences_for_scheduler` gives only the order number and the
//!   release sequence.
//! - The `MemoryDumpManager` registration in the constructors and destructors
//!   of `DawnCachingInterfaceFactory` and `GrShaderCache`. The C++ `OnMemoryDump`
//!   methods are ported, with the dump as a `ProcessMemoryDump` trait object.
//!   No crate has `base::trace_event::MemoryDumpManager`.
//! - `dawn_caching_interface.cc`: the `LoadCacheDataConverter` and
//!   `StoreCacheDataConverter` specializations. They turn raw Dawn pointers into
//!   spans, and this crate has no unsafe code.
//!
//! ## Tests not ported
//! - The tests of `shared_image_pool_unittest.cc` (20),
//!   `dawn_caching_interface_unittest.cc` (18) and `gr_shader_cache_unittest.cc`
//!   (9) are all ported in `shared_image_pool/tests.rs`,
//!   `dawn_caching_interface/tests.rs` and `gr_shader_cache/tests.rs`.
//!
//! ## Differences from the C++
//! - `ValueValidator` is generic over `PartialEq + Copy`. `IsValid` takes the
//!   value by value, as the C++ does. `GetValues` returns a slice.
//! - `DCHECK` and `CHECK` in the ported files are `debug_assert!` and
//!   `assert!`. A `SharedImageInfo` that fails the premultiplied check returns
//!   `None` instead of crashing.
//! - `ImageInfo` has two constructors, `new` and `with_color_space`.
//! - `SharedImagePool` is a box that derefs to `PoolInner`, which is shared
//!   through `Rc`. The C++ `SharedImagePoolBase` is folded into it.
//! - `ClientImage` keeps its mutable fields in `Cell`s, because the pool and
//!   the caller share it through `Rc`.
//! - The reclaim timer is a posted task on the `TaskQueue`, kept as a
//!   `TaskId` and cancelled when the pool is dropped.
//! - Order numbers of the blocking runner are `u64`.
//! - `GetDefaultGpuDiskCacheSize` and the stateful memory pressure flag are
//!   passed in by the caller. `base::kStatefulMemoryPressure` is in no crate.
//! - The Dawn handle map is a `HashMap`, and the caller passes the memory
//!   limit to each memory consumer method.
//! - The Skia `PersistentCache` and `GrDirectContext` are traits here, and the
//!   histogram sink is [`gr_shader_cache::GrShaderCacheHistograms`].
//! - [`gr_shader_cache::GrShaderCache`] owns its `Client` as a `Box`. The C++
//!   keeps a raw pointer that the caller owns. Dropping the cache drops the
//!   client.
//! - `CacheKeyHash` uses the standard hasher of the key bytes. The C++ value is
//!   `base::FastHash` (CityHash), which no crate has. The C++ value may change
//!   without warning, and it is not observable, since keys compare by bytes.
//! - The cache-hit trace event name of the default Dawn backend is not kept,
//!   since tracing is left out. The backend is
//!   `chrome_updater_s2::memory_cache::MemoryCache`, which takes no name.
//! - `ClientImage::on_memory_dump` is not virtual: a client type cannot override
//!   it.
//! - `SharedImagePool::get_weak_ptr` is a `Weak` to the shared state of the
//!   pool, not to the pool box. It expires when the pool is dropped, as the C++
//!   `WeakPtr` does.
//! - The Android expectation of `TestAggressiveCacheAndMemoryPressure` is not
//!   ported, because it is only for that platform.
//! - `DCHECK` in `RemoveValues` is a `debug_assert!`.

pub mod blocking_sequence_runner;
pub mod dawn_caching_interface;
pub mod gr_shader_cache;
pub mod shared_image_pool;
pub mod value_validator;
