// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `components/update_client`, slice 2.
//!
//! ## State
//!
//! This crate has not been accepted, because 13 of the 25 C++ tests of the
//! Safe Browsing database are not ported, and a failed update of a store
//! replaces the old store.
//!
//! ## C++ files covered
//!
//! - `components/update_client/protocol_serializer.{h,cc}`
//! - `components/update_client/protocol_serializer_json.{h,cc}`
//! - `components/update_client/protocol_handler.{h,cc}`
//! - `components/update_client/crx_cache.{h,cc}` (in `crx_cache.rs`)
//! - `components/safe_browsing/core/browser/db/sb_database.{h,cc}` (in
//!   `sb_database.rs`)
//!
//! ## Not ported
//!
//! - `sb_database.cc` has three helpers that are read inline in the
//!   function that uses them: the test factories (`GetDatabaseFactory`,
//!   `GetStoreFactory`) and the checksum reply (`OnChecksumVerified`). They
//!   are missing as separate functions.
//! - `sb_database` needs `v4_store.h` and `v5_store.h`, which no crate has.
//!   The database takes the store factories in [`sb_database::SbDatabaseEnv`],
//!   so the V4 and V5 stores can be added later without changing it.
//!
//! ## Tests not ported
//!
//! - `components/update_client/crx_cache_unittest.cc`: all tests are
//!   ported in `crx_cache/tests.rs`.
//! - `components/safe_browsing/core/browser/db/sb_database_unittest.cc`: the
//!   tests that use a fake store are ported in `sb_database/tests.rs`, with
//!   the checksum tests `VerifyChecksumCalledAsync` and
//!   `VerifyChecksumCancelled`. Not ported yet, with the reason for each:
//!   - `TestApplyUpdateWithNewStates`, `CleanupExtraFilesAfterUpdate`,
//!     `TestApplyUpdateWithNoNewState`, `TestApplyUpdateWithEmptyUpdate` and
//!     `TestApplyUpdateWithInvalidUpdate`: the fake store here has no
//!     `apply_update`, so the update cannot reach the store. The
//!     `CleanupExtraFilesAfterUpdate` test also reads real store files.
//!   - `VerifyChecksumCorruptedStoreAndReset`: it corrupts a real store file
//!     and runs the real checksum of the store.
//!   - `DeleteUnusedStoreFilesOnStartup`,
//!     `DeleteUnusedStoreFilesOnStartup_NoUnusedFiles` and
//!     `UnusedStoreFilesNotDeletedWhenFeatureDisabled`: they use the default
//!     store factories and real store files.
//!   - `UsingWeakPtrDropsCallback` and `TestFactorySelection`: not ported
//!     yet. `TestFactorySelection` also reads the `V4StoreRead` and
//!     `V5StoreRead` histograms that the real stores record.
//!   - `TestRecordFileSizeHistograms` and `TestRecordDatabaseUpdateLatency`:
//!     they use the default store factories, so they need the real stores.
//! - The C++ tests of `protocol_serializer_unittest.cc` and
//!   `protocol_serializer_json_unittest.cc` are ported under different names
//!   in `protocol_serializer.rs` and `protocol_serializer_json.rs`.
//!
//! ## Differences from the C++
//!
//! - The `component-updater-compat-protocols` switch is passed to
//!   `ProtocolSerializerJson::new`, since there is no process command line.
//! - `crx_cache`: the C++ `SequenceBound` of `CrxCacheImpl` is replaced by
//!   direct calls on the calling thread. The callbacks are posted to the
//!   `TaskQueue` that the cache is given, as the C++ posts them to the
//!   calling sequence. `Flush` takes two optional callbacks, `reply` and
//!   `sync_done`, instead of the C++ `base::OnceClosure` pair.
//!   `ImportantFileWriter` and `RetryFileOperation` are the stand-ins of
//!   `components-prefs-s1` and `components-zucchini-s2`. The multimap of
//!   app IDs is a sorted `Vec`. `CrxCache` is not `RefCounted`, and takes an
//!   `Rc<dyn Primitives>` for the hash checks.
//! - `sb_database`: `SBDatabase` is held in an `Rc<RefCell<_>>`, and its tasks
//!   hold a `Weak` to it. The C++ weak pointers that `StopOnUIThread`
//!   invalidates are replaced by a `stopped` flag. The database is dropped at
//!   once, not on the database sequence. `AreAllStoresAvailable` and
//!   `AreAnyStoresAvailable` take `&mut self`, since `SbStore::has_valid_data`
//!   takes `&mut self`. The process-wide factories are thread-local, and are
//!   used only by tests.
//! - A failed store update is not handled. In C++, `V4Store::ApplyUpdate` and
//!   `V5Store::ApplyUpdate` pass a null `SBStorePtr` to `UpdatedStoreReady`,
//!   which keeps the old store and only finishes the update. Here the
//!   callback type `UpdatedStoreReadyCallback` in `components-safe-browsing-s6`
//!   gets an `SbStorePtr`, which has no null value, so the database always
//!   puts the new store in place. The fix needs a null-capable `SbStorePtr`
//!   or an `Option` in that callback, in `components-safe-browsing-s6`.
//! - The histograms are recorded with `Histograms::record`, which takes only a
//!   name and a sample. The bucket layouts of the C++ are not set: the 50
//!   exact linear buckets of `SizeLinear`, the custom time range and 50
//!   buckets of `UpdateLatency`, and the time units of `UmaHistogramTimes`.
//! - The Windows `is_wow64` field is not ported.
//! - `GetOSVersion` reads `/proc/sys/kernel/osrelease`, and the physical
//!   memory size is read from `/proc/meminfo`. Both are empty or zero if
//!   they cannot be read.
//! - The `updaters` node is serialized only when the serializer is built
//!   with `ProtocolSerializerJson::with_google_chrome_branding(true)`, which
//!   stands for the `GOOGLE_CHROME_BRANDING` build flag. It is off by default.
//! - The request ID is a version 4 UUID from `chromium_base::token::SystemRandom`.
//! - The JSON tests check the parsed JSON values instead of matching regular
//!   expressions (RE2), since this crate uses no outside dependencies. The
//!   values that depend on the machine (request and session IDs, OS and
//!   architecture names, the hardware fields and the OS version) are checked
//!   for their type only.
//! - The first `Serialize` test gets its ping from a fake `PersistedData`
//!   with the same date values as `CreatePersistedData`. The fake implements
//!   the whole trait in memory, and is not the real store.

pub mod crx_cache;
pub mod protocol_handler;
pub mod protocol_serializer;
pub mod protocol_serializer_json;
pub mod sb_database;
