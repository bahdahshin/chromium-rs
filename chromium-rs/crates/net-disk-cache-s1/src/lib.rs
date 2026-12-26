// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/disk_cache`: the blockfile on-disk
//! format, the file wrappers, the cache directory utilities and the
//! experiment and size helpers.
//!
//! ## State
//!
//! This crate has been accepted. The files with missing rows in `PORTED.tsv`
//! are listed below, with reasons.
//!
//! ## C++ files covered
//!
//! - `net/disk_cache/backend_experiment.{h,cc}` as [`backend_experiment`]
//! - `net/disk_cache/basic_cache_file.{h,cc}` as [`basic_cache_file`]
//! - `net/disk_cache/cache_util.{h,cc}` and `cache_util_posix.cc` as
//!   [`cache_util`]
//! - `net/disk_cache/cache_entry_hasher.h` as [`cache_entry_hasher`]
//! - `net/disk_cache/memory_entry_data_hints.h` as [`memory_entry_data_hints`]
//! - `net/disk_cache/blockfile/addr.{h,cc}` as [`blockfile::addr`]
//! - `net/disk_cache/blockfile/bitmap.{h,cc}` as [`blockfile::bitmap`]
//! - `net/disk_cache/blockfile/disk_format_base.h` as
//!   [`blockfile::disk_format_base`]
//! - `net/disk_cache/blockfile/disk_format.{h,cc}` as [`blockfile::disk_format`]
//! - `net/disk_cache/blockfile/errors.h` as [`blockfile::errors`]
//! - `net/disk_cache/blockfile/experiments.h` as [`blockfile::experiments`]
//! - `net/disk_cache/blockfile/file.{h,cc}` and `file_posix.cc` as
//!   [`blockfile::file`]
//! - `net/disk_cache/blockfile/file_block.h` as [`blockfile::file_block`]
//! - `net/disk_cache/blockfile/file_lock.{h,cc}` as [`blockfile::file_lock`]
//! - `net/disk_cache/blockfile/in_flight_io.{h,cc}` as [`blockfile::in_flight_io`]
//! - `net/disk_cache/blockfile/mapped_file.{h,cc}` and `mapped_file_posix.cc`
//!   as [`blockfile::mapped_file`]
//! - `net/disk_cache/blockfile/stress_support.h` as [`blockfile::stress_support`]
//! - `net/disk_cache/simple/simple_backend_version.h` as
//!   [`simple::simple_backend_version`]
//! - `net/disk_cache/simple/simple_histogram_macros.h` as
//!   [`simple::simple_histogram_macros`]
//! - `net/disk_cache/sql/sql_shared_cache_blob_handle.h` as
//!   [`sql::sql_shared_cache_blob_handle`]
//!
//! ## Not ported
//!
//! - `net/disk_cache/blockfile/file_posix.cc`: `File::platform_file`. It returns
//!   the operating system's file handle, which safe Rust does not have. The
//!   file is a [`net_http_s4::cache_file::CacheFile`] instead.
//! - `base::File`, `base::FilePath`, `base::SimpleFileEnumerator` and the thread
//!   pool. [`basic_cache_file::BasicCacheFile`] wraps a `std::fs::File`, and the
//!   file system is the caller's [`net_http_s4::disk_cache::FileSystem`].
//! - `mmap`. [`blockfile::mapped_file::MappedFile`] keeps a copy of the mapped
//!   region; see the differences below.
//! - The Windows, Apple, Android and Fuchsia code. The ChromeOS branch of
//!   `MoveCache` is ported, but not selected, since the Linux build is the one
//!   ported.
//! - The byte layout of the on-disk structures is written by `to_bytes` and
//!   read by `from_bytes` in the packed, little-endian layout of the C++ structs,
//!   with the sizes that the C++ `static_assert`s check. The C++ writes the
//!   native byte order, which is little-endian on the targets Chromium builds
//!   for. The C++ `volatile` of `BlockFileHeader::updating` is not kept.
//! - The stress-cache checks, which are off in the normal build. The macros
//!   [`stress_notreached`] and [`stress_dcheck`] do nothing.
//! - The `CacheEntryHasher` trait is defined in `net-http-s4`, where the trivial
//!   hasher is ported. [`cache_entry_hasher`] re-exports it, so its
//!   `GetEntryHashKey` is not defined in this crate.
//! - The logs (`LOG`, `DPLOG`), the tracing and the `DCHECK`s of the sequence
//!   and thread checks. The `DCHECK`s that check values are `debug_assert!`.
//!
//! ## Tests not ported
//!
//! - `net/disk_cache/blockfile/bitmap_unittest.cc`, `Map`: its last part changes
//!   the bytes that a bitmap shares, which safe Rust cannot do while the bitmap
//!   borrows the words. The port changes the word through the bitmap, and checks
//!   that the caller's words see it. [`blockfile::bitmap::to_uint32_span`] copies
//!   the bytes into words, in native byte order.
//! - `net/disk_cache/cache_util_unittest.cc`,
//!   `CleanupDirectoryFailsWhenParentDirectoryIsInaccessible`: it removes the
//!   permissions of the parent directory with `chmod`, and expects the rename of
//!   the cache directory to fail. The test needs a user that is not `root`,
//!   since `root` ignores the permission bits. The test is not ported, and the
//!   reason is the environment, not the port. Run as `root`, the expected failure
//!   does not happen, so the test cannot pass in a root sandbox.
//! - `net/disk_cache/cache_util_unittest.cc`, `MoveCacheFailsForSymlinkAndRenameFailure`:
//!   the part with a read-only parent directory, which expects the rename to
//!   fail. It is the same case as above and is not ported. The other checks of
//!   that test are ported.
//!
//! The other tests of the four `*_unittest.cc` files are ported with the same
//! inputs and expected values, in the `tests` modules of their files.
//!
//! ## Differences from the C++
//!
//! - Asynchronous operations run on the calling thread, before the call returns.
//!   Their callbacks are posted to a [`net_http_s4::external::SequencedTaskRunner`]
//!   that the caller sets, so the callbacks run later, as in C++. Without that
//!   runner, an asynchronous call with a callback returns false.
//!   `wait_for_pending_io_for_testing` and `drop_pending_io` do nothing, since no
//!   operation is pending when they run.
//! - [`blockfile::in_flight_io`] runs its operations on the calling thread, and
//!   its pending list is kept in the order the operations were posted, not by
//!   address. Waiting for a completion does not block.
//! - [`blockfile::mapped_file::MappedFile`] keeps a copy of the mapped region.
//!   [`blockfile::mapped_file::MappedFile::flush`] and the drop of the file write
//!   the copy back. Until then, the file does not show the changes made through
//!   `as_span`. A region that is larger than the file reads zeros past its end.
//!   `flush` and the drop write the whole region, including the parts that did
//!   not change, where C++ writes only the changed pages. When the region is
//!   larger than the file, that write extends the file to the size of the
//!   region. A crash before the flush loses the header and bitmap changes.
//! - `cache_util` deletes entries with `symlink_metadata`, in place of the
//!   file-descriptor calls `openat`, `fstatat` and `unlinkat`. The result is the
//!   same unless another process changes the directory during the deletion.
//!   `remove_dir_all` deletes a path, as `DeletePathRecursively` does.
//! - [`cache_util::cleanup_directory`] takes the runner for the background
//!   deletion and the runner for the reply. It renames the directory on the
//!   calling thread.
//! - The sizes are byte counts in `i64`, in place of `base::ByteSize`.
//!   [`cache_util::preferred_cache_size`] takes the feature list, since the
//!   experiment is read from it. [`cache_util::preferred_cache_size_for_path`]
//!   takes the disk space from a [`cache_util::DiskSpace`] trait, in place of
//!   `base::SysInfo::AmountOfDiskSpace`.
//! - [`backend_experiment`] takes the [`chromium_base::feature::FeatureList`] to
//!   read, in place of the global one.
//! - [`basic_cache_file::BasicCacheFile`] reads and writes with positional
//!   calls. `read` and `write` are best-effort, as `base::File::Read` is: they
//!   loop until the whole buffer is done, or the file ends, or an error occurs,
//!   and an error after some bytes returns those bytes. `read_and_check` and
//!   `write_and_check` are the whole-buffer comparison of `base::File`. The
//!   `base::File::Error` values are the same numbers. An `errno` that is not
//!   listed maps to `FILE_ERROR_FAILED`.
//! - [`blockfile::bitmap::Bitmap::new`] zeroes its memory when `clear_bits` is
//!   false, since uninitialized memory is not used. `to_uint32_span` returns the
//!   words as a copy, read in native byte order.
//! - [`blockfile::disk_format`] structs are plain Rust structs with the C++
//!   fields. `to_bytes` and `from_bytes` write and read the on-disk layout. The
//!   packed `RankingsNode` is 40 bytes in memory and 36 bytes on disk, see
//!   `RANKINGS_NODE_DISK_SIZE`. `from_bytes` returns `None` on short input, and
//!   `Index::from_bytes` does not allocate a table larger than its data.
//! - A `NOTREACHED()` is a `debug_assert!` or a `None` result, and does not
//!   stop the program. `simple_cache_histogram_name` returns `None` for the
//!   memory and removed-media caches.
//! - Histograms are chosen by [`simple::simple_histogram_macros`] as names. The
//!   kind of histogram is the caller's choice.
//! - `CHECK`s on arguments from the caller are `assert!`s, as in
//!   `Bitmap::new`, and an index outside a span panics as a failed `CHECK`.

pub mod backend_experiment;
pub mod basic_cache_file;
pub mod blockfile;
pub mod cache_entry_hasher;
pub mod cache_util;
pub mod memory_entry_data_hints;
pub mod simple;
pub mod sql;
