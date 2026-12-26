// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/variations` and of the
//! segmentation platform storage files that use them.
//!
//! The files of this crate, with the C++ file that each one ports:
//!
//! - `processed_study`: `components/variations/processed_study.{h,cc}`.
//! - `study_filtering`: `components/variations/study_filtering.{h,cc}`.
//! - `variations_associated_data`: `components/variations/variations_associated_data.{h,cc}`.
//! - `version_wildcard`: the wildcard version matching of `base/version.cc`,
//!   which `study_filtering.cc` uses through `base::Version`.
//! - `training_data_cache`: `components/segmentation_platform/internal/data_collection/training_data_cache.{h,cc}`.
//! - `cached_result_provider`: `components/segmentation_platform/internal/database/cached_result_provider.{h,cc}`.
//! - `storage_service`: `components/segmentation_platform/internal/database/storage_service.{h,cc}`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `StorageService`'s constructors that take a storage directory and a
//!   `leveldb_proto::ProtoDatabaseProvider`, and the one that takes leveldb
//!   `ProtoDatabase` objects. They create `SignalDatabaseImpl`,
//!   `ModelManagerImpl`, `DatabaseMaintenanceImpl` and `CachedResultWriter`,
//!   which no crate ports, and they need leveldb. The constructor that takes
//!   the six components is `storage_service::StorageService::new`.
//! - `DumpWithoutCrashing` of `variations_associated_data.cc`, which needs the
//!   crash reporter. No crate ports it.
//! - `IsStudyExpired` (`study_filtering.h`). The header declares it, but no
//!   file of the source tree defines or calls it.
//! - `ClearAllVariationParams`, which clears the `base::FieldTrialList` params.
//!   No crate ports field trials.
//! - `GroupMapAccessor::GetInstance`. The C++ singleton is replaced by a
//!   `thread_local` map (see the differences below).
//! - The `PassKey` parameters of the C++ `AssociateGoogleVariationID`
//!   functions, which only restrict which C++ code may call them.
//! - The `#if` branches for Windows, macOS, iOS, Android and Fuchsia. They are
//!   not ported and are not counted in `PORTED.tsv`.
//!
//! ## Tests not ported
//!
//! - `ProcessedStudyTest.InitInvalidUtf8ForcingFlag` checks that a forcing flag
//!   that is not valid UTF-8 makes the study invalid. The Rust proto decoder
//!   rejects a string field that is not valid UTF-8 (`wire::Error::InvalidUtf8`)
//!   before the study is read, so the case cannot be built. The ASCII and
//!   non-ASCII forcing flag cases are ported.
//!
//! All other C++ unit tests are ported under the same names
//! (`processed_study_unittest.cc`, `study_filtering_unittest.cc`,
//! `variations_associated_data_unittest.cc`, `training_data_cache_unittest.cc`
//! and `cached_result_provider_unittest.cc`). Where a C++ input is not valid
//! UTF-8, the Rust test uses a valid non-ASCII character instead.
//! `InitInvalidDisableFeatureName` uses U+00EA where the C++ uses the byte
//! 0xAA. Both inputs are rejected as an invalid feature name.
//!
//! ## Differences from the C++
//!
//! - `VariationsLayers` (`variations_layers.h`) is not ported in any slice. The
//!   two calls that `study_filtering.cc` makes on it are the
//!   `study_filtering::VariationsLayers` trait. `study_filtering::NoLayers` is
//!   the default, the same as `VariationsLayers()` with no seed.
//! - The process-wide `GroupMapAccessor` singleton is a `thread_local` map.
//!   Each thread has its own associations, so tests on different threads do not
//!   share them.
//! - The name-based functions take the `ObsoletePrimitives` implementation as a
//!   parameter. The C++ hashes the trial name through `hash_name` with the SHA-1
//!   primitives, and the Rust passes the primitives in.
//! - UMA histograms are recorded on the `chromium_base::metrics::Histograms`
//!   handle that the caller passes. C++ records them on the global histogram
//!   system.
//! - `base::Time::Now()` is not called. Functions that take the current time
//!   take it as a parameter, and the tests use a fixed time.
//! - The `variations_associated_data` tests do not use `base::FieldTrial`, which
//!   is not ported. A `FakeTrial` in the test module assigns the group the way
//!   the C++ `MockEntropyProvider(0.9)` does: the value is 0.9 times the total
//!   probability, and groups are chosen in the order they were appended.
//! - `CachedResultProvider` keeps only the results it read in its constructor.
//!   It does not keep the configs or the prefs, which C++ stores.
//! - A missing study or a missing config gives `None` or `-1` in Rust.

pub mod cached_result_provider;
pub mod processed_study;
pub mod storage_service;
pub mod study_filtering;
#[cfg(test)]
mod test_support;
pub mod training_data_cache;
pub mod variations_associated_data;
pub mod version_wildcard;
