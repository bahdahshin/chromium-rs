// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the hash prefix containers and the store base of Safe Browsing,
//! and of two IndexedDB files that the same slice holds.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `components/safe_browsing/core/browser/db/hash_prefix_container.h`
//! - `components/safe_browsing/core/browser/db/hash_prefix_container.cc`
//! - `components/safe_browsing/core/browser/db/hash_prefix_map.h`
//! - `components/safe_browsing/core/browser/db/hash_prefix_map.cc`
//! - `components/safe_browsing/core/browser/db/sb_store.h`
//! - `components/safe_browsing/core/browser/db/sb_store.cc`
//! - `content/browser/indexed_db/status.h`
//! - `content/browser/indexed_db/status.cc`
//! - `content/browser/indexed_db/indexed_db_external_object_storage.h`
//! - `content/browser/indexed_db/indexed_db_external_object_storage.cc`
//!
//! ## Not ported
//!
//! - The crash keys of `FileInfo::Matches` and the `DVLOG` of the checksum in
//!   `MergeUpdateLoop` are left out, since they are logging.
//! - The `base::ScopedBlockingCall` annotations of `ReadFromDisk` and
//!   `WriteToDisk` have no effect here, so they are left out.
//! - `HashPrefixList` (`hash_prefix_list.h`) is in the source tree, but no crate
//!   ports it. The V5 write path is generic over
//!   [`hash_prefix_container::HashPrefixContainer`], and nothing here
//!   instantiates it with a `HashPrefixList`.
//! - `crx_file::id_util` (`components/crx_file/id_util.h`) is not ported by any
//!   crate. The two functions that the store calls are copied into
//!   `crx_id_util`.
//! - The LevelDB status class and the LevelDB environment helpers are not in
//!   the source tree. They are the [`status::LevelDbStatus`] trait, and the
//!   numeric values of the `LEVELDB_STATUS_*` constants are not compared.
//! - `sql::Database` is not ported. [`status::SqlDatabaseErrors`] is the part
//!   that the status uses.
//! - The `blink::mojom::FileSystemAccessTransferToken` and `mojo::PendingReceiver`
//!   types of the external-object callbacks are generic parameters.
//!
//! ## Tests not ported
//!
//! None. All 15 `TEST_F` of `hash_prefix_map_unittest.cc` are ported in
//! `hash_prefix_map_tests`. The store and the other crates have no unit test in
//! this slice.
//!
//! ## Differences from the C++
//!
//! - Files are read into memory with `std::fs::read`, not memory-mapped.
//! - The histograms go to a sink for each thread, see [`histograms`].
//! - A `base::File::Error` is derived from [`std::io::ErrorKind`]. `EIO`,
//!   `ENFILE` and `EMFILE` use the Linux numbers of x86-64 and AArch64.
//! - The task runner is [`task_runner::SequencedTaskRunner`]. Values of this
//!   crate are not `Send`, so `RunsTasksInCurrentSequence()` is always true for
//!   [`chromium_base::task::TaskQueue`], and the `PostTask` path of `Clear` runs
//!   only for another runner.
//! - `HashPrefixMap` keeps its files in a `BTreeMap`, so they are written in
//!   order of prefix size.
//! - A store file that is unreadable in part is parsed from the bytes read
//!   before the error. A failed parse leaves the caller's file format as it was,
//!   where the C++ may leave a partly parsed one.
//! - [`sb_store::cleanup_extra_files`] matches file names with their lossy UTF-8
//!   form.
//! - [`sb_store::merge_update_loop`] takes the [`crypto_s1::primitives::Primitives`]
//!   that computes the SHA-256.
//! - The default `Skip` of a file stream reads and discards the bytes, and
//!   returns 0 when it skipped them all.
//! - `FileInfo::matches` panics for a zero prefix size. `FileInfo::finalize`
//!   reports an invalid total size for it, and `HashPrefixMap::get_prefix_info`
//!   counts zero prefixes for it.
//! - `HashPrefixMap::read_from_disk` returns `AdditionsSizeUnexpectedFailure`
//!   for a prefix size of zero.
//! - `HashPrefixMap::clear` on a task runner other than the current one takes
//!   the map out at once, and drops it on that runner. The entries are gone
//!   from the map when `clear` returns.
//! - `Status::io_error` has no default message, and it panics on an empty one.

pub mod crx_id_util;
pub mod file_error;
pub mod hash_prefix_container;
pub mod hash_prefix_map;
pub mod histograms;
pub mod indexed_db_external_object_storage;
pub mod sb_store;
pub mod status;
pub mod task_runner;

#[cfg(test)]
mod hash_prefix_map_tests;
