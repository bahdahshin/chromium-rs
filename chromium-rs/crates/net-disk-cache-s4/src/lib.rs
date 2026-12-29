// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/disk_cache`.
//!
//! The C++ files ported here, with the module that covers each one:
//!
//! - `disk_cache/blockfile/block_files.{h,cc}`: [`blockfile::block_files`]
//! - `disk_cache/blockfile/stats.{h,cc}`: [`blockfile::stats`]
//! - `disk_cache/simple/simple_version_upgrade.{h,cc}`:
//!   [`simple::simple_version_upgrade`]
//! - `disk_cache/sql/exclusive_operation_coordinator.{h,cc}`:
//!   [`sql::exclusive_operation_coordinator`]
//! - `disk_cache/sql/sql_shared_cache_isolated_database_queries.h`:
//!   [`sql::sql_shared_cache_isolated_database_queries`]
//! - `quic/quic_address_mismatch.{h,cc}`: [`quic_address_mismatch`]
//! - `ssl/ssl_key_logger_impl.{h,cc}`: [`ssl_key_logger_impl`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Logging. `LOG`, `DVLOG` and the stress-test macros (`STRESS_NOTREACHED`,
//!   `STRESS_DCHECK`) have no counterpart. Failures are reported through return
//!   values. `LogMessageFailedUpgradeFromVersion` in `simple_version_upgrade.cc`
//!   is therefore not ported.
//! - `DCHECK`s. Caller contracts are not checked. Where C++ asserts, the port
//!   returns false or `None` instead, or does nothing.
//! - `base::ThreadChecker` in `BlockFiles`. The object is not checked for use
//!   from a single thread.
//! - `FLAG_WIN_EXCLUSIVE_WRITE` in `CreateBlockFile`. It is a Windows-only flag.
//! - `BlockHeader()`, the default constructor of a null header. The Rust type
//!   cannot hold a null header, and callers use `Option` instead.
//! - `PassKey` in the exclusive operation coordinator. A private constructor
//!   does its job.
//! - The `read_contents` branch of `BlockFiles::IsValid`. The C++ flag is a
//!   `static` that is never set, so the branch never runs.
//! - The memory fences of `BlockHeader::CreateMapBlock` and `DeleteMapBlock`.
//!   The header is a copy, so the order of the writes is the order of the
//!   stores; see below.
//! - `UpgradeIndexV5V6` in `simple_version_upgrade.h`. The header declares it,
//!   but no definition of it is in the source tree of this slice.
//!
//! ## Tests not ported
//!
//! - `AllQueriesHaveValidPlan` in
//!   `sql_shared_cache_isolated_database_queries_unittest.cc`. It checks the
//!   SQLite query plan with `EXPLAIN QUERY PLAN`. This crate has only the
//!   database trait, not a SQLite database, so the test cannot run here.
//!
//! The other C++ tests of the slice are ported: the eight block-file tests, the
//! four stats tests, the eight simple-cache upgrade tests, the twelve
//! coordinator tests, and the one QUIC address test
//! (`QuicAddressMismatchTest.GetAddressMismatch`). The query module also has a
//! test that every query has text; it is not a C++ test. The `DiskCacheTest`
//! fixture is replaced by a temporary folder per test. The test that Chromium
//! disables on ChromeOS (`MAYBE_BlockFiles_Grow`) runs here.
//!
//! ## Differences from the C++
//!
//! - `MappedFile` (in `net-disk-cache-s1`) is a copy of the mapped bytes, not a
//!   memory mapping. Changes reach the file when the file is flushed, and when
//!   it is dropped.
//! - `BlockHeader` owns a copy of the header. A change is made on the copy and
//!   committed with a store and a flush, which is the `ScopedFlush` of C++. The
//!   `updating` counter of `FileLock` is therefore visible in the file only at a
//!   commit, not while the lock is held.
//! - `MappedFile::flush` writes the whole mapped region, not only the pages that
//!   changed.
//! - `BlockFiles` takes the folder and an `Rc<dyn FileSystem>`. Files are created
//!   and deleted through that trait, and folders are listed with `std::fs`.
//! - Arithmetic on the counters read from a file wraps. The counters come from
//!   disk, so they can be corrupt, and wrapping keeps the port from panicking.
//! - `CreateMapBlock` restarts the scan at chunk 0 when a hint is out of range.
//! - `Stats::init_size_histogram` uses a per-thread first-time flag. C++ uses a
//!   per-process one.
//! - `Stats::get_ratio` returns 0 when the hit counter is 0, and also when the
//!   hit and miss counters add up to 0, since that sum is the divisor.
//! - `BlockFiles::create_block_file` deletes an existing file first when `force`
//!   is set, and then creates the file. C++ truncates it with
//!   `FLAG_CREATE_ALWAYS`. The file system trait has no truncate flag.
//! - The exclusive operation coordinator has its own scope guard, since the
//!   crate has no shared one. Its histograms go through the stand-in recorder of
//!   `chromium-base`.
//! - The SSL key logger writes on a detached worker thread, in place of a
//!   sequenced task runner. `Drop` does not wait for the worker. The `finish`
//!   method waits for it, and is added for callers that need the writes on disk.
//! - The SSL key logger writes each line in full, including any NUL bytes.
//!   `SetFile` takes effect on the worker thread, not on the calling thread.
//! - Defaults of the C++ parameters are not in the Rust signatures. The Rust
//!   callers pass `cache_type` to `upgrade_simple_cache_on_disk` (C++ defaults it
//!   to `DISK_CACHE`), and `low_priority` to the coordinator's posting methods
//!   (C++ defaults it to `false`).
//! - `Stats::new` zero-fills the counters and the size buckets. C++ leaves them
//!   uninitialized until `Init` is called.
//! - The `QUIC_*_MISMATCH` values are `i32` constants, because the C++ enum has
//!   repeated values.
//! - `BlockFiles_Recover` takes its random order and sizes from a small
//!   generator in the test, not from the C++ `InsecureRandomGenerator`, so the
//!   inputs differ. The checks are the same.
//! - The constants were taken from the C++ sources in this slice, and the
//!   block-file header constants come from `net-disk-cache-s1`.

pub mod blockfile;
pub mod quic_address_mismatch;
pub mod simple;
pub mod sql;
pub mod ssl_key_logger_impl;
