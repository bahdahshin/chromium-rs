// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `components/update_client`, slice 2.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - `sb_database` needs `v4_store.h` and `v5_store.h`, which no crate has.
//!   The database takes the store factories in [`sb_database::SbDatabaseEnv`],
//!   so the V4 and V5 stores can be added later without changing it. The real
//!   stores are in no slice, so the tests of `sb_database` use fake stores.
//!
//! ## Tests not ported
//!
//! - `components/update_client/crx_cache_unittest.cc`: all 21 tests are
//!   ported in `crx_cache/tests.rs`.
//! - `components/safe_browsing/core/browser/db/sb_database_unittest.cc`: 23 of
//!   the 25 tests are ported in `sb_database/tests.rs`. The 22 `TEST_P` tests
//!   run once with the V4 stores and once with the V5 stores, as in C++. Not
//!   ported, with the reason for each:
//!   - `VerifyChecksumCorruptedStoreAndReset`: it corrupts the active hash file
//!     of a real store, and then needs the checksum that the real store
//!     computes when it reads the file again. The real stores are
//!     `v4_store.cc` and `v5_store.cc`, which are in no slice.
//!   - `TestFactorySelection`: it checks the `V4StoreRead` and `V5StoreRead`
//!     results, which the real stores record when they read their files, and
//!     the `ReadyOnStartup` values that come from those reads. The real stores
//!     are `v4_store.cc` and `v5_store.cc`, which are in no slice.
//! - `components/update_client/protocol_serializer_unittest.cc`: its one test
//!   is `build_update_check_extra_request_headers_matches_cpp`.
//! - `components/update_client/protocol_serializer_json_unittest.cc`: its
//!   `Serialize` test is `serialize_request_with_app_and_ping` and
//!   `serialize_minimal_app_with_same_version_update`, `DownloadPreference` is
//!   `download_preference_is_serialized_only_when_set`,
//!   `UpdaterStateAttributes` is `updater_state_attributes_are_serialized` and
//!   `DomainJoined` is `domain_joined_is_serialized_only_when_known`.
//!   `compat_protocols_switch_changes_accept_format` is an extra test.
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
//!   once, not on the database sequence, so a callback of an update that has
//!   not run yet is dropped with the database. `AreAllStoresAvailable` and
//!   `AreAnyStoresAvailable` take `&mut self`, since `SbStore::has_valid_data`
//!   takes `&mut self`. The process-wide factories are thread-local, and are
//!   used only by tests.
//! - `sb_database`: the C++ `CheckStores` and `VerifyChecksums` get the stores
//!   when they are posted. Here they find the stores when they run. A store
//!   that an update replaces before then is the new one, where C++ uses the old.
//! - `sb_database`: a store update that fails gives no new store, and the
//!   database keeps the old one. `UpdatedStoreReadyCallback` takes an
//!   `Option<SbStorePtr>` for this.
//! - `sb_database`: `get_stores_matching_full_hash` without a reply task
//!   runner replies on the callback task runner that the database was
//!   created with. C++ replies on the sequence that calls it. A lookup that
//!   is still queued when the database is dropped never calls its callback,
//!   while C++ runs it, because the queued task does not need the database
//!   object to be alive.
//! - `sb_database` tests: the fake store applies an update with the writer of
//!   `components-safe-browsing-s6`. It writes a store file and an active hash
//!   file, and the cleanup of old files is the real `cleanup_extra_files`. An
//!   update is valid when it is a V4 full or partial update, or when a V5
//!   response does not claim entries whose encoded data is empty. The C++
//!   fakes run the real update. The fake does not check checksums, and its
//!   states are text. The histograms are read from the sink of the thread,
//!   and each parameterized run has its own thread, so that they start empty.
//! - The histograms are recorded with `Histograms::record`, which takes only a
//!   name and a sample. The bucket layouts of the C++ are not set: the 50
//!   exact linear buckets of `SizeLinear`, the custom time range and 50
//!   buckets of `UpdateLatency`, and the time units of `UmaHistogramTimes`.
//! - The Windows `is_wow64` field is not ported.
//! - `GetOSVersion` reads `/proc/sys/kernel/osrelease`, which is the release
//!   that `uname` reports. The physical memory size is read from `MemTotal`
//!   in `/proc/meminfo`. C++ takes `sysconf(_SC_PHYS_PAGES)` times the page
//!   size, which can differ slightly. Both are empty or zero if they cannot be
//!   read.
//! - The `updaters` node is serialized only when the serializer is built
//!   with `ProtocolSerializerJson::with_google_chrome_branding(true)`, which
//!   stands for the `GOOGLE_CHROME_BRANDING` build flag. It is off by default.
//! - The request ID is a version 4 UUID from `chromium_base::token::SystemRandom`.
//! - The JSON tests compare the whole request with the regular expressions
//!   of the C++ tests, as parsed values. The values that depend on the
//!   machine or on the run are checked for their type and removed before the
//!   comparison: the request ID, the OS name and architecture, the hardware
//!   values and the OS version.
//! - The first `Serialize` test gets its ping from a fake `PersistedData`
//!   with the same date values as `CreatePersistedData`. The fake implements
//!   the whole trait in memory, and is not the real store.

pub mod crx_cache;
pub mod protocol_handler;
pub mod protocol_serializer;
pub mod protocol_serializer_json;
pub mod sb_database;
