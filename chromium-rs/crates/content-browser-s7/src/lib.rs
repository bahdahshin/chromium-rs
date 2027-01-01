// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `content/browser` directory (slice
//! `content-browser-s7`).
//!
//! ## State
//!
//! This crate has not been accepted, because no reviewer has compared all of
//! its files with the C++ yet.
//!
//! ## Not ported
//!
//! - The constructors and `SetPeer` of the byte stream classes are done by
//!   `create_byte_stream`, and `RunNextContinuation` of the cache storage
//!   scheduler is the closure that `wrap_callback_to_run_next` returns. Their
//!   rows in `PORTED.tsv` name those functions.
//!
//! ## Tests not ported
//!
//! Every test of `content/browser/byte_stream_unittest.cc`,
//! `content/browser/devtools/request_body_collector_unittest.cc` and
//! `content/browser/cache_storage/cache_storage_scheduler_unittest.cc` is
//! ported. The scheduler tests have other names in Rust: for example
//! `dropping_the_scheduler_inside_an_operation_is_safe` is
//! `CacheStorageSchedulerTest.TaskDeletesScheduler`.
//!
//! ## Differences from the C++
//!
//! - Everything runs on one thread. The byte stream writer and reader each
//!   have a `TaskQueue`, and the posted tasks carry the data.
//! - The cache storage scheduler gets `max_shared_ops` from its caller, since
//!   the feature parameter is not read from a global feature list here.
//! - The conditional cache deletion helper gets a URL parser from its caller
//!   instead of calling `GURL` directly.
//! - Blink and device mojom types that are not in `chromium-mojom` are defined
//!   in the modules that use them, with the names of the C++ types.
//! - The C++ `base::Unretained` and `WeakPtr` objects are `Rc` and `Weak`.
//! - The C++ destructors that only release members are not written, as Rust
//!   drops the members.
//! - `FixedFileSystemAccessPermissionGrant::get_display_name` converts the
//!   path with lossy UTF-8, since the trait returns a `String`.
//! - `request_body_collector`: a reader that finds its data pipe empty and
//!   still open posts a poll with `POLL_INTERVAL` (1 ms, chosen here), since
//!   mojo in this crate has no handle watcher. The pipe has the default
//!   capacity of `CreateDataPipe(nullptr)`, 64 KiB (`mojo/core/core_ipcz.cc`).
//!   A reader does not reserve memory from the size that the getter reports.
//!   A size that does not fit in `usize`, and an element without a type, are
//!   reported as `Error reading blob` and `Unsupported entry`. A released
//!   getter is reported as `Unsupported entry`. Dropping the collector before
//!   it completes drops the callback without running it.
//! - `byte_stream` tests: the buffers hold their bytes in a `VectorIOBuffer`
//!   instead of an `IOBufferWithSize`, and the test fixture has its own
//!   counter for the bytes, not a static one. The null buffer of
//!   `ByteStream_WriteOverflow` is an empty buffer, since `write` takes a
//!   buffer and not a pointer that may be null.

pub mod byte_stream;
pub mod cache_storage_operation;
pub mod cache_storage_scheduler;
pub mod conditional_cache_deletion_helper;
pub mod display_feature;
pub mod emulated_smart_card_transaction;
pub mod file_system_access_watch_scope;
pub mod fixed_file_system_access_permission_grant;
pub mod gpu_main_thread_factory;
pub mod log_console_message;
pub mod media_stream_metrics;
pub mod origin_trials_utils;
pub mod persistent_repeating_timer;
pub mod prefetch_dns_prober;
pub mod preloading_trigger_type_impl;
pub mod request_body_collector;
pub mod save_package_serialization_handler;
pub mod video_playback_metrics;
