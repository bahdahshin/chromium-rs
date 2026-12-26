// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the shared proto database and the history sync metadata pieces of
//! Chromium's `components/leveldb_proto/internal` and
//! `components/history/core/browser` (the `keyword_search_term_util`,
//! `sync/history_backend_for_sync.h`, `sync/history_sync_metadata_database` and
//! `sync/visit_id_remapper` files).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `proto_database_selector`: only the `ProtoDatabaseInitState` enum and
//!   `record_init_state` are ported. The `ProtoDatabaseSelector` class is not in
//!   this slice. `record_init_state` records into the `ProtoDB.SharedDbInitStatus`
//!   histogram of the `Histograms` it is given.
//! - `shared_proto_database_client.cc`: only the parts that the central class
//!   uses are ported. `IsCorrupt` and the cleanup of obsolete clients are not.
//!   The cleanup is supplied through the `ObsoleteClientsCleaner` trait.
//! - `shared_proto_database.h`: `kDelayToClearObsoleteDatabase` is declared in
//!   C++ but never defined or used, so it is not ported.
//! - `shared_proto_database.cc`: the only histogram of the file is
//!   `ProtoDB.SharedDbInitStatus`, which is recorded. The DFAKE and sequence
//!   checks are not ported; the single-threaded `Rc`/`RefCell` ownership and the
//!   `TaskQueue` replace them.
//! - `history_sync_metadata_database`: the `SyncMetadataStore` implementation is
//!   not ported. Its entity storage keys are 8 binary bytes, while
//!   `components-sync-s2`'s `SyncMetadataStore` takes `&str` keys. The data type
//!   state read (`GetDataTypeState`) and the whole-store read
//!   (`GetAllSyncMetadata`) are ported, with the keys as bytes (see the
//!   differences below).
//! - `keyword_search_term_util.cc`: the `CollapseWhitespace` helper is ported
//!   locally, and `ToLower` uses the ICU text services of `third-party-api`.
//!   The `base::Time` local midnight conversion is taken as a parameter.
//!
//! ## Tests not ported
//!
//! All six TESTs of `history_sync_metadata_database_unittest.cc` are ported.
//! The five that open an in-memory `sql::Database` run against a stand-in
//! database in `history_sync_metadata_database/tests.rs`. That stand-in is not
//! SQLite. It knows only the SQL of the `history_sync_metadata` table, the
//! `meta` table statements of `sql::MetaTable`, and the literal `INSERT` that
//! the corrupt-data test runs. Its rules are listed in that module's
//! documentation. Transactions are not modeled in it.
//!
//! The reads `get_all_entity_metadata` and `get_all_sync_metadata` have their
//! own tests in the same module, which C++ does not have.
//!
//! `keyword_search_term_util.cc` has no C++ unit test file, so none is ported
//! for it. Its tests in this crate are written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - `SharedProtoDatabase` is owned by an `Rc` (built with `Rc::new_cyclic`),
//!   and its clients hold a `Weak` reference to it. The C++ code uses a raw
//!   pointer and refcounted pointers.
//! - `SharedProtoDatabase::new` takes the `Histograms` that the database records
//!   into, where C++ records into the global UMA histograms.
//! - The calling sequence is passed in explicitly as a `TaskQueue` argument,
//!   where C++ uses `SequencedTaskRunner::GetCurrentDefault()`.
//! - `update_client_metadata_async` always posts its work. Shutdown cancels the
//!   pending obsolete-clients cleanup at once.
//! - The posted removal of the obsolete clients holds a `Weak` reference. If the
//!   database has been dropped when the removal is due, the removal does not run.
//!   The C++ removal keeps the database alive until it is done.
//! - Dropping the database drops its LevelDB and metadata database on the
//!   current thread. The C++ destructor posts their deletion to the database
//!   sequence.
//! - When the global metadata is not loaded, the corruption count that the
//!   client metadata write records is 0.
//! - `get_all_entity_metadata` and `get_all_sync_metadata` return the rows as a
//!   list of (storage key bytes, metadata), and a [`HistorySyncMetadata`] for the
//!   whole store, instead of filling a `MetadataBatch`. `MetadataBatch` keys its
//!   entries by `&str`, which cannot hold the binary keys. A row that does not
//!   parse makes them return `None`, without the rows before it, where C++ returns
//!   false with the rows before it already in the batch.
//! - The `now`, `FeatureList` and time zone that C++ reads from globals or
//!   helpers are explicit parameters of the keyword search term functions.
//! - `sort_and_truncate` uses a full stable sort, where C++ uses `partial_sort`.
//!   The order of equal scores can differ from C++. `score_order` maps a missing
//!   score to negative infinity and compares with `total_cmp`, so NaN has a
//!   defined place.
//! - `flat_map_from_entries` keeps the first of each duplicate key, the same as
//!   `base::flat_map` built from a vector. It uses a stable sort.
//! - `GetClient_DifferentThreads` runs its second client on a second `TaskQueue`
//!   of the same thread, not on another OS thread.
//! - Functions that fail on caller data return `bool` or `Option`. Outside the
//!   tests, the panics are the `debug_assert!` calls, which are the C++ DCHECKs
//!   (for example a data type other than HISTORY, or a visit ID of 0 in
//!   `register_visit`), and `storage_key_to_micros_since_windows_epoch` (and
//!   `storage_key_to_visit_time`, which calls it), which panic for a key that is
//!   not 8 bytes, as the C++ `first<8>()` does.
//!

pub mod history_backend_for_sync;
pub mod history_sync_metadata_database;
pub mod keyword_search_term_util;
pub mod proto_database_selector;
pub mod shared_proto_database;
pub mod shared_proto_database_client;
pub mod visit_id_remapper;
