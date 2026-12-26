// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `components/variations` (the seed reader
//! and writer), `components/safe_browsing` (the backoff operator and the web UI
//! URLs) and `sql` (the database memory dump provider).
//!
//! All four pairs of files of `components/variations` and `components/safe_browsing`
//! and the one of `sql` have their functions ported. The unit tests are not:
//! none of the 71 cases of `seed_reader_writer_unittest.cc` is ported one-to-one
//! yet (listed below), so the crate is not complete.
//!
//! ## State
//!
//! This crate has not been accepted, because most C++ tests of the seed reader
//! and writer are not ported.
//!
//! ## Files covered
//!
//! - `components/safe_browsing/core/browser/utils/backoff_operator.{h,cc}` as
//!   [`backoff_operator`]
//! - `components/safe_browsing/core/common/web_ui_constants.{h,cc}` as
//!   [`web_ui_constants`]
//! - `sql/database_memory_dump_provider.{h,cc}` as
//!   [`database_memory_dump_provider`]
//! - `components/variations/seed_reader_writer.{h,cc}` as [`seed_reader_writer`],
//!   with the stand-ins [`seed_file_writer`], [`seed_file_info`], [`seed_codec`],
//!   [`field_trial`] and [`channel`]
//! - `components/variations/variations_safe_seed_store.{h,cc}` as
//!   [`variations_safe_seed_store`]
//!
//! ## Not ported
//!
//! - The Android and iOS parts of `seed_reader_writer.cc`: the `SeedFiles_V16`
//!   group and the platform branches that choose it. Only the Linux and
//!   ChromeOS group, `SeedFilesLaunched`, is ported.
//! - zstd and zlib. The workspace has no codec, so [`seed_codec::SeedCodec`] is
//!   a trait that the caller implements. Without a codec the seed file cannot be
//!   read or written.
//!
//! ## Stand-ins
//!
//! - [`field_trial`]: the `base::FieldTrialList` and `base::FieldTrial` that the
//!   seed trial uses. The workspace has none. The group choice follows the C++
//!   algorithm.
//! - [`channel`]: `version_info::Channel`, which the workspace does not have.
//! - [`seed_file_writer`]: the `ImportantFileWriter` that the seed uses. It keeps
//!   the 1 second interval, the serializer callback, the before and after
//!   callbacks and the failure path, with a unique temporary file name. The
//!   `components-prefs-s1` stand-in has a fixed 10 second interval and no
//!   failure path, so it is not used.
//! - [`seed_file_info`]: `StoredSeedInfo` with the seed as raw bytes. The
//!   `chromium-proto` string field rejects binary data, so the seed is kept
//!   outside it.
//!
//! ## Tests not ported
//!
//! Nine Rust tests in `seed_reader_writer_tests.rs` cover the Local State path,
//! the sentinel, the country and permanent-country prefs, and the size limit and
//! round trip of the codec. None of them is a one-to-one port of a C++ case, so
//! all 71 cases of `seed_reader_writer_unittest.cc` are still open:
//!
//! - `ExpectedFieldTrialGroupAllChannelsTest`: `NoSeedFileDir`, `NoEntropyProvider`
//! - `ExpectedFieldTrialGroupAssignedTest`: `AssignedGroup`
//! - `ExpectedFieldTrialGroupUnknownTest`: `NotAssignedGroup`
//! - `SeedReaderWriterSeedFilesGroupTest` (47): `WriteSeed`, `ClearSeed`,
//!   `ClearSessionCountryCode`, `UpdateStoredSeedInfoFields`,
//!   `UpdateStoredSeedInfoFieldsAfterAllowToPurgeSeedDataFromMemory`,
//!   `ReadSeedFileBasedSeed`, `MigrateSeedFileTimestamps`,
//!   `MigrateSeedFileTimestampsKeepsMostRecent`, `DeferredReadRunsOnceOnFirstAccess`,
//!   `DeferredCallbacksCanDestroyReader`, `DeferredRawStorePreservesFileParseError`,
//!   `DeferredReadCallbacksObserveEarlierMutations`,
//!   `PendingFileReadObservesStoreOrClear`,
//!   `DeferredReadsShareNonBlockingInitialization`,
//!   `DeferredReadCallbackMigratesSeedFileTimestamps`,
//!   `DeferredReadFallbackUsesCurrentLocalStateMetadata`,
//!   `DeferredStorePreservesOmittedCountries`,
//!   `DeferredClearPreservesCountriesAfterInitialization`,
//!   `DeferredClearAllSkipsReadAndPersistsEmptyState`,
//!   `ClearAllSkipsPendingReadWithoutRestoringOldSeed`, `ReadEmptySeedFile`,
//!   `FallbackToLocalState`, `FallbackToLocalStateWithSentinel`,
//!   `DeferredMissingSeedFileSkipsEmptyMigrationWrite`,
//!   `ReadMissingSeedFileEmptyLocalState`, `ReadMissingSeedFileEmptyCorruptGzip`,
//!   `ReadMissingSeedFileEmptyInvalidBase64`, `ReadSeedData`,
//!   `ReadSeedDataCorruptGzip`, `ReadSeedDataExceedsSizeLimit`,
//!   `ReadSeedData_LimitSizeSeed`, `ReadSeedDataCallback`,
//!   `ReadSeedDataCallbackCorruptGzip`, `ReadSeedDataCallbackExceedsSizeLimit`,
//!   `ReadSeedDataCallback_LimitSizeSeed`, `CommitPendingWrite`,
//!   `ReadSeedDataAfterAllowToPurgeSeedDataFromMemory`,
//!   `WriteSeedDataAfterAllowToPurgeSeedDataFromMemory`,
//!   `EmptySeedIsKeptInMemoryAfterAllowToPurgeSeedDataFromMemory`,
//!   `SentinelIsKeptInMemoryAfterAllowToPurgeSeedDataFromMemory`,
//!   `DoNotPurgeSeedDataWhileBackgroundWriteInFlight`,
//!   `PurgeSeedDataAfterBackgroundSerializeFailure`,
//!   `RunOrScheduleOnSuccessfulWrite_RunsImmediatelyWhenIdle`,
//!   `RunOrScheduleOnSuccessfulWrite_DefersUntilInFlightWriteFinishes`,
//!   `RunOrScheduleOnSuccessfulWrite_WaitsForAllInFlightWrites`,
//!   `RunOrScheduleOnSuccessfulWrite_WaitsForTimerScheduledWrite`,
//!   `RunOrScheduleOnSuccessfulWrite_KeepsCallbackAfterFailedSerialization`
//! - `SeedReaderWriterLocalStateGroupsTest` (17): `DeferredMetadataStoreAndClearUseLocalState`,
//!   `WriteSeed`, `ClearSeed`, `ClearSessionCountryCode`, `ReadLocalStateBasedSeed`,
//!   `EmptySeedFilePathIsValid`, `ReadSeedData`, `ReadSeedDataCorruptBase64`,
//!   `ReadSeedDataCorruptGzip`, `ReadSeedDataExceedsSizeLimit`,
//!   `ReadSeedData_LimitSizeSeed`, `ReadSeedDataCallback`,
//!   `ReadSeedDataCallbackCorruptBase64`, `ReadSeedDataCallbackCorruptGzip`,
//!   `ReadSeedDataCallbackExceedsSizeLimit`, `ReadSeedDataCallback_LimitSizeSeed`,
//!   `NoSeedFile`
//! - `SeedReaderWriterAllGroupsTest` (3): `ReadSeedDataEmptySeedData`,
//!   `ReadSeedDataSentinel`, `NullSeedDatePreservesExistingSeedDate`
//!
//! The seed file cases need [`field_trial`] set up through `EntropyProviders`.
//! That type needs an `ObsoletePrimitives` implementation, which is not in this
//! crate's dependencies, so the seed file path cannot be run from here yet. This
//! is a limit of the crate's dependencies, not a reason to leave a case out.
//!
//! ## Differences from the C++
//!
//! - The zstd and gzip calls go through [`seed_codec::SeedCodec`]. The tests use
//!   a fake codec that keeps the data and mimics the frame size header. It does
//!   not check compression.
//! - `SeedReaderWriter` is a handle over shared state. Its callbacks hold `Weak`
//!   references, and a flag says whether the handle is alive. The C++ uses weak
//!   pointers.
//! - Histograms go to the `chromium_base::metrics::Histograms` the caller
//!   passes. Timings are the ticks of the file queue.
//! - When zstd output is shorter than the declared size, the rest of the buffer
//!   is zero, as in C++.
//! - The C++ seed file writer is created with the histogram suffix
//!   `VariationsSeedsV2`. [`seed_file_writer`] records no histograms, so that
//!   suffix is not used.
//!
//! ## Tests of the other files
//!
//! The four `TEST_F` cases of `backoff_operator_unittest.cc` are ported as
//! `test_backoff_and_timer_reset`, `test_backoff_and_request_success_reset`,
//! `test_exponential_backoff` and `test_exponential_backoff_with_reset_on_success`.
//! `sql/database_memory_dump_provider.cc` has no unit test in the C++ tree.
//!
//! ## Differences in the other files
//!
//! - `BackoffOperator::new` takes the [`chromium_base::task::TaskQueue`] that
//!   the timer posts to. The C++ uses the current sequence. The queue also
//!   gives the time, where the C++ uses `base::Time::Now()`. The timer's task
//!   and the operator share state through an `Rc`, and the task holds a `Weak`.
//!   Dropping the operator cancels the timer, as the C++ destructor does.
//! - `web_ui_constants` compares a `GURL` with each match URL, parsed with
//!   `url_parse_s1::gurl`, which is the C++ `GURL(char*)` conversion. The
//!   constants are `&str`, since the C++ `char[]` values are ASCII.
//! - `DatabaseMemoryDumpProvider` holds the connection as an `Arc<dyn SqliteDb>`
//!   in place of a raw `sqlite3*`. `reset_database` drops that `Arc`. The
//!   SQLite calls are the trait [`database_memory_dump_provider::SqliteDb`], and
//!   the trace calls are [`database_memory_dump_provider::ProcessMemoryDump`],
//!   since `base/trace_event` is not in the workspace. The dump name holds the
//!   address of the provider, as the C++ holds `this`. In Rust that address
//!   changes if the value is moved, so the name is only stable while the
//!   provider stays where it is.
//! - The `size` sum of the three SQLite values is computed in `int` in C++. Here
//!   it uses wrapping `i32` addition. A negative `int` is converted to `u64`
//!   with the sign extended, as in C++.
//! - The `DCHECK` that the shared cache size equals the private cache size is
//!   left out, since it is inside `#if DCHECK_IS_ON()`. The other `DCHECK`s are
//!   `debug_assert!`s.

pub mod backoff_operator;
pub mod channel;
pub mod database_memory_dump_provider;
pub mod field_trial;
pub mod seed_codec;
pub mod seed_file_info;
pub mod seed_file_writer;
pub mod seed_reader_writer;
#[cfg(test)]
mod seed_reader_writer_tests;
pub mod variations_safe_seed_store;
pub mod web_ui_constants;
