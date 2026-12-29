// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/optimization_guide/core`
//! and `components/web_package/signed_web_bundles`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `components/optimization_guide/core/delivery/model_store_metadata_entry.{h,cc}`:
//!   [`model_store_metadata_entry`].
//! - `components/optimization_guide/core/filters/hints_component_util.{h,cc}`:
//!   [`hints_component_util`].
//! - `components/optimization_guide/core/hints/hint_cache.{h,cc}`: [`hint_cache`].
//! - `components/optimization_guide/core/hints/optimization_guide_store.{h,cc}`:
//!   [`optimization_guide_store`].
//! - `components/optimization_guide/core/hints/optimization_guide_decider.h`:
//!   [`optimization_guide_decider`].
//! - `components/optimization_guide/core/hints/push_notification_manager.{h,cc}`:
//!   [`push_notification_manager`].
//! - `components/web_package/signed_web_bundles/types.h`: [`types`].
//!
//! ## Not ported
//!
//! - `components/optimization_guide/core/hints/optimization_guide_store.h`:
//!   `GetPredictionModelEntryKeyPrefix` is declared, but the `.cc` does not
//!   define it, so it is not ported.
//!
//! ## Tests not ported
//!
//! The tests of the C++ unit test files are ported: the 3 tests of
//! `model_store_metadata_entry_unittest.cc`, the 18 tests of
//! `hints_component_util_unittest.cc`, the 43 tests of
//! `optimization_guide_store_unittest.cc`, the 3 tests of
//! `push_notification_manager_unittest.cc` and the 27 tests of
//! `hint_cache_unittest.cc`. The tests of `hint_cache_unittest.cc` use an
//! in-memory fake database instead of LevelDB, as the module docs of
//! [`hint_cache`] say.
//!
//! ## Differences from the C++
//!
//! - `model_store_metadata_entry`: the C++ reads the command line, the feature
//!   list and `base::Time::Now()` from globals. Here the caller passes them.
//!   `ModelStoreMetadataEntry` is a copy of the dictionary, not a pointer into
//!   the pref store. A model base dir that is not UTF-8 is not stored.
//!   `GetValidModelDirs` returns a `BTreeSet<PathBuf>`, which orders the paths
//!   by component, not as `std::set<FilePath>` orders them. In
//!   `PurgeAllInactiveMetadata` the expiry check uses one time for the whole
//!   run.
//! - `hints_component_util`: RE2 is a `RegexEngine` that the caller passes in,
//!   and CityHash is passed in as a function. The file is read with
//!   `std::fs::read`. The `DCHECK`s on the component data are not checked.
//! - `optimization_guide_store`: the store task runner is not passed in, and
//!   the callbacks run when the database calls them. The database must not call
//!   a callback during the call that started the operation. Histograms go to
//!   the `Histograms` that the caller passes in, and
//!   `LOCAL_HISTOGRAM_CUSTOM_TIMES` records milliseconds without the bucket
//!   range. Keys are `String`, and a key that is not UTF-8 is not loaded.
//!   `FindHintEntryKey` returns the key, or `None`. The `DCHECK`s are not
//!   checked. `host_model_features_update_time_` is not kept, since nothing
//!   reads it. The key helpers `GetMetadataEntryKeyPrefix` and the others are
//!   defined in `components-omnibox-s1`, and the functions here call them. The
//!   enums `MetadataType` and `StoreEntryType` are defined there too; the
//!   `static_assert` on the proto enum size is not checked.
//! - `push_notification_manager`: the delegate and the observers are held as
//!   `Weak`, as the C++ holds them without owning them. The `DCHECK`s of
//!   `OnDelegateReady` are not checked. If no delegate is set, the payload is
//!   still recorded and given to the observers, and the delegate call is
//!   skipped.
//! - `optimization_guide_decider`: the `friend` classes of
//!   `CanApplyOptimizationOnDemand` cannot be written in Rust. The method is
//!   public here. The two `CanApplyOptimization` overloads are two methods.
//! - `hint_cache`: the differences are in the module docs. The
//!   `base::HashingLRUCache` that it uses is a stand-in in the private module
//!   `hashing_lru_cache`, with the same eviction order, because that header is
//!   in no slice. Its `get` and `peek` do not keep a list: each entry has the
//!   number of its last access.
//! - `types`: `PublicKey`, `BinaryData` and `AttributesMap` only.

mod hashing_lru_cache;
pub mod hint_cache;
pub mod hints_component_util;
pub mod model_store_metadata_entry;
pub mod optimization_guide_decider;
pub mod optimization_guide_store;
pub mod push_notification_manager;
pub mod types;

#[cfg(test)]
mod test_pref_store;
