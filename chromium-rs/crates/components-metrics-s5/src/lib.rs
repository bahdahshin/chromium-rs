// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/metrics/persistent_system_profile.{h,cc}`: in
//!   [`persistent_system_profile`].
//! - `components/history/core/browser/download_constants.h`: in
//!   [`download_constants`].
//! - `components/history/core/browser/download_types.{h,cc}`: in
//!   [`download_types`].
//! - `components/history/core/browser/download_slice_info.{h,cc}`: in
//!   [`download_slice_info`].
//! - `components/history/core/browser/download_row.{h,cc}`: in [`download_row`].
//! - `components/history/core/browser/history_database_params.{h,cc}`: in
//!   [`history_database_params`].
//! - `components/history/core/browser/journeys/journeys_sync_metadata_database.{h,cc}`:
//!   in [`journeys_sync_metadata_database`].
//!
//! The base allocator that the system profile is stored in is the trait
//! [`persistent_memory_allocator::PersistentMemoryAllocator`]. It is in
//! `base/metrics/persistent_memory_allocator.{h,cc}`, which is in no slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `base::PersistentMemoryAllocator` itself (`base/metrics`). The system
//!   profile is written against the trait instead, see
//!   [`persistent_memory_allocator`].
//! - `MetricsLog::RecordCoreSystemProfile`, `base::SysInfo` and the
//!   `GetOperatingSystemName` helper of the test file: they belong to
//!   `components/metrics/metrics_log.cc` and `base/system`, which are in no
//!   crate of this slice.
//! - `DLOG(WARNING)` and `DUMP_WILL_BE_NOTREACHED()`, which only log or report
//!   to the crash system. `SCOPED_CRASH_KEY_NUMBER` is the same.
//! - The `SEQUENCE_CHECKER` and `DCHECK_CALLED_ON_VALID_SEQUENCE` checks.
//!   `PersistentSystemProfile` holds `Rc`s, so it cannot leave its thread.
//! - `base::Singleton` is a thread-local in [`GlobalPersistentSystemProfile`]:
//!   each thread has its own profile.
//! - `base::RandBytes` of `RecordSplitting`: the test writes fixed bytes of the
//!   same length, since this crate has no random source.
//!
//! ## Tests not ported
//!
//! `components/metrics/persistent_system_profile_unittest.cc`: 17 of the 18
//! `TEST_F` are ported. `RecordCoreSystemProfile` is not: it runs
//! `MetricsLog::RecordCoreSystemProfile`, which is in
//! `components/metrics/metrics_log.cc` (in no crate), and it compares the
//! `SysInfo` of the machine.
//!
//! The fake allocator of the tests is a stand-in for
//! `base::LocalPersistentMemoryAllocator`. It follows the rules of the C++
//! allocator that the tests depend on, and the test
//! `CorruptUnalignedSegmentSize` corrupts the block size of the fake.
//!
//! `components/history/core/browser/download_slice_info_unittest.cc`: the one
//! `TEST` is ported.
//!
//! `components/history/core/browser/journeys/journeys_sync_metadata_database_unittest.cc`:
//! the tests are ported with `sql::Database` replaced by a fake database in the
//! tests of the journeys module, which runs the statements of the class and of
//! `sql::MetaTable`.
//!
//! ## Differences from the C++
//!
//! - `IntToDownloadState`, `IntToDownloadDangerType` and the `NOTREACHED()`
//!   cases return `None` instead of crashing, since the values come from the
//!   database.
//! - `ConvertIntToDownloadId` returns an `Option` instead of an out parameter.
//! - A `DownloadRow` string that may hold binary data is a `Vec<u8>`.
//! - `JourneysSyncMetadataDatabase::GetAllSyncMetadata` takes the storage key
//!   of each row as a `String`, since `MetadataBatch` takes `&str` keys. A key
//!   that is not UTF-8 makes the read fail. The C++ keeps the bytes of the key.
//! - `PersistentSystemProfile` hashes the bytes of the field trial names and
//!   groups, as the C++ does, so names that are not UTF-8 are hashed too.
//! - `base::FilePath` is a `PathBuf`. `version_info::Channel` is the enum of
//!   `components-variations-s2`.

pub mod download_constants;
pub mod download_row;
pub mod download_slice_info;
pub mod download_types;
pub mod history_database_params;
pub mod journeys_sync_metadata_database;
pub mod persistent_memory_allocator;
pub mod persistent_system_profile;

pub use persistent_system_profile::{GlobalPersistentSystemProfile, PersistentSystemProfile};
