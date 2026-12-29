// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of one slice of Chromium's `leveldb_proto` internals
//! and of `components/update_client/persisted_data`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/leveldb_proto/internal/leveldb_database.{h,cc}` as
//!   [`leveldb_database`]
//! - `components/leveldb_proto/internal/proto_leveldb_wrapper.{h,cc}` as
//!   [`proto_leveldb_wrapper`]
//! - `components/leveldb_proto/internal/unique_proto_database.{h,cc}` as
//!   [`unique_proto_database`]
//! - `components/leveldb_proto/internal/migration_delegate.{h,cc}` as
//!   [`migration_delegate`]
//! - `components/update_client/persisted_data.{h,cc}` as [`persisted_data`]
//!
//! The LevelDB library is not ported. Its interface is in [`leveldb`].
//!
//! ## Not ported
//!
//! - The LevelDB library itself, including its on-disk log and table formats,
//!   file locking and the `leveldb_env` wrapper. No LevelDB crate is available,
//!   so [`leveldb`] declares the operations that these files use and
//!   [`leveldb::MemoryEnv`] stands in for the file system. Databases are not
//!   written to disk, so existing Chromium databases cannot be read.
//! - `DFAKE_SCOPED_LOCK`, thread and sequence checkers (`DCHECK_CALLED_ON_VALID_SEQUENCE`,
//!   `DETACH_FROM_SEQUENCE`). Each object runs on one [`chromium_base::task::TaskQueue`],
//!   so the checks have nothing to check. The `DCHECK`s that test arguments are
//!   kept as `debug_assert!`s or `assert!`s.
//! - `DLOG` and `LOG` messages, and the note about a database size histogram.
//!   This slice records no metrics.
//! - The `Enums::InitStatus` and `Callbacks` aliases from `proto_database`,
//!   which are in `components-history-s1::proto_database`.
//! - Windows, Apple, Android and Fuchsia code paths. None are in this slice.
//!
//! ## Tests not ported
//!
//! None. All 42 `TEST` and `TEST_F` cases of `unique_proto_database_unittest.cc`
//! (28) and `persisted_data_unittest.cc` (14) are ported with the same
//! expected values. Three differences apply:
//!
//! - The tests that serialize `TestProto` messages use the bytes `id=data` in
//!   [`unique_proto_database`]'s tests, because the protobuf layer is not
//!   ported. The keys and the count of entries are the same.
//! - The tests with a real LevelDB on disk use [`leveldb::MemoryEnv`].
//!   `TestCorruptDBReset` corrupts the database by marking it, not by editing
//!   bytes on disk.
//! - The `ThreadingTest` fixtures run on one [`chromium_base::task::TaskQueue`].
//!   The C++ `TestingPrefServiceSimple` is replaced by a pref service built in
//!   the test module, because `components-prefs-s2::test_support` is private.
//!
//! ## Differences from the C++
//!
//! - Services are passed to the objects, not read from globals. The pref
//!   service comes from a provider closure (`PrefServiceProvider`), the clock
//!   and the sequence come from the [`chromium_base::task::TaskQueue`], and the
//!   random source comes from a [`chromium_base::token::Random`]. The
//!   `base::FeatureList` is a field of [`leveldb_database::DbContext`].
//! - `base::OnceCallback` and `base::RepeatingCallback` are `Box<dyn FnOnce>` and
//!   `Rc<dyn Fn>`. A callback that the C++ code runs and then drops is simply
//!   consumed.
//! - `base::WeakPtr` in `MigrationDelegate` is an `Rc` whose count tells
//!   whether the delegate is still alive. A callback posted for a dropped
//!   delegate does not run.
//! - `base::PostTaskAndReplyWithResult` is `ProtoLevelDbWrapper::post_and_reply`:
//!   it runs the work on the queue and posts the reply back to the same queue.
//!   The reply runs on the same sequence as the caller, as in C++.
//! - `KeyFilter` is nullable in C++ (`base::NullCallback`). It is an
//!   `Option<&KeyFilter>` or `Option<KeyFilter>` here, and `None` means the
//!   same as a null callback.
//! - `leveldb_env::Options` is [`leveldb::Options`]. It has an `env` field,
//!   which is an `Rc<dyn DbEnv>`, instead of a pointer to a global.
//! - `base::Uuid::GenerateRandomV4` is built from two `next_u64` calls of the
//!   random source, with the version and variant bits set. The `RotatePingFreshness`
//!   and `SetDateLastData` behaviour is the same.
//! - `PersistedData` is a trait with one method per C++ virtual method.
//!   `PersistedDataImpl` is private. `CreatePersistedData` returns a
//!   `Box<dyn PersistedData>`.
//! - `SetDateLastData` takes a `Box<dyn FnOnce()>` callback, not an
//!   `OnceClosure`. A negative day number posts the callback without writing.
//! - `CHECK` is `assert!`, and the `# Panics` section of each function says
//!   which checks panic.
//! - The `ActivityDataService` is kept in a `RefCell` and is borrowed while it
//!   runs. A callback that the service runs before it returns must not call
//!   back into the same `PersistedData`, or the call panics. The C++ has no
//!   such limit. The callbacks of the test service are posted, so the tests
//!   do not hit it.
//! - The read options of the key scan in `LevelDbApi::load_keys_and_entries_while`
//!   are not applied. The `fill_cache` option has no effect on the stand-in
//!   database in [`leveldb`], so the entries returned do not depend on it.

pub mod leveldb;
pub mod leveldb_database;
pub mod migration_delegate;
pub mod persisted_data;
pub mod proto_leveldb_wrapper;
pub mod unique_proto_database;
