// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `components/variations` (the seed reader
//! and writer), `components/safe_browsing` (the backoff operator and the web UI
//! URLs) and `sql` (the database memory dump provider).
//!
//! All four pairs of files of `components/variations` and `components/safe_browsing`
//! and the one of `sql` have their functions ported. The unit tests of
//! `seed_reader_writer_unittest.cc` are ported as 71 Rust tests, one per case.
//! Their inputs and expected values were not compared with the C++ one by one.
//!
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - The Android and iOS parts of `seed_reader_writer.h` and `.cc`: the
//!   `kSeedFilesGroup` constant (`SeedFiles_V16` on Android and iOS, where the
//!   Rust has only `SeedFilesLaunched`), and the 50% and 10% probabilities of
//!   `SetUpSeedFileTrial` on Android and iOS. The Rust has only the Linux and
//!   ChromeOS values: control 0 and seed files 100.
//! - The Android gzip branches of `Compress` and `Uncompress` in
//!   `seed_reader_writer.cc`, which are used only where zstd is not used. Only
//!   the zstd path is ported.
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
//! None. The C++ test `DeferredCallbacksCanDestroyReader` runs in both of its
//! variants in `group.rs`. With `clear_before_reply` set, the clear runs on a
//! copy of the shared state, so a callback can drop the handle while the clear
//! runs, as the C++ callback drops the reader inside `ClearAllSeedInfo()`.
//!
//! The cases are in `seed_reader_writer_tests`. Each Rust test has the name of
//! one C++ test and runs over the parameter combinations of that C++ test, so
//! one Rust test can stand for several C++ instances. In these modules:
//!
//! - `channels.rs`: the 4 `ExpectedFieldTrialGroup*` cases.
//! - `group.rs`: the 47 `SeedReaderWriterSeedFilesGroupTest` cases.
//! - `local_state.rs`: the 17 `SeedReaderWriterLocalStateGroupsTest` cases.
//! - `all_groups.rs`: the 3 `SeedReaderWriterAllGroupsTest` cases.
//!
//! The seed file path (`ReadSeedFile`, `ScheduleSeedFileWrite`,
//! `ProcessSeedFileReadResult`, `MigrateFromLocalStateToSeedFile`) runs in the
//! tests of `group.rs` against real files in a temporary directory.
//!
//!
//! ## Differences from the C++
//!
//! - The zstd and gzip calls go through [`seed_codec::SeedCodec`]. The tests use
//!   a fake codec that keeps the data and checks it with a checksum. A zstd frame
//!   is `ZS`, the body and the checksum, so its content size is the body length,
//!   and a damaged frame fails the checksum. It does not compress.
//! - The C++ uses two sequences: the file task runner and the owning sequence.
//!   Here they are two [`chromium_base::task::TaskQueue`]s. `SeedReaderWriterParams`
//!   has an `owner_queue`, which runs the replies of the file work and the
//!   callbacks. It defaults to the file queue, which is the C++ behavior when one
//!   sequence is used. The seed file writes run on the file queue, as in C++, and
//!   their completions run on the owner queue.
//! - The C++ tests block the file thread with `WaitableEvent`s. Here the file
//!   queue is not run until the test runs it, so a queued task stands for a blocked
//!   thread.
//! - `SeedReaderWriter` is a handle over shared state. Its callbacks hold `Weak`
//!   references, and a flag says whether the handle is alive. The C++ uses weak
//!   pointers.
//! - Histograms go to the `chromium_base::metrics::Histograms` the caller
//!   passes. Timings of the seed reader (decompression and compression) use
//!   `Clock::now_ticks` of the file task queue, which is the queue's clock and
//!   not `base::TimeTicks::Now()` directly; a test clock can replace it. Timings
//!   of the seed file writer are measured with `std::time::Instant`.
//! - When zstd output is shorter than the declared size, the rest of the buffer
//!   is zero, as in C++.
//! - The C++ seed file writer is created with the histogram suffix
//!   `VariationsSeedsV2`. [`seed_file_writer`] records the same histograms to the
//!   [`chromium_base::metrics::Histograms`] of the caller:
//!   `ImportantFile.FileReplaceResult` (after the rename, 0 or 2),
//!   `ImportantFile.WriteDuration` (after the rename) and
//!   `ImportantFile.SerializationDuration` (when the scheduled write takes the
//!   data), each with the suffix and with `.All`. Not recorded for the seed
//!   file: `ImportantFile.FileReplaceRetryCount` (Windows only),
//!   `ImportantFile.SerializationSize` (only the data serializer path, which the
//!   seed file does not use) and `ImportantFile.MissingFileRestoreResult` (only
//!   `RestoreMissingFileIfNeeded`, which no seed file code calls).
//! - Like C++, the seed file writer keeps `previous_data_size` at 0, since only
//!   the data serializer path sets it. The temporary file is kept, as in C++,
//!   when the rename fails and the target is missing. Its name is not the C++
//!   name.
//! - The base64 decoding of the stored seed uses a lookup table, and the test
//!   helpers encode in whole groups. The stored seed is decoded in C++ by
//!   `base::Base64DecodeEarlyStartup`, which calls the `modp_b64` decoder. Its
//!   source is not in the source tree, so the rules of the Rust decoder were not
//!   compared with it.
//! - The tests' `CreateVariationsSeed()` returns the bytes `variations seed with
//!   TestStudy`, not a serialized `VariationsSeed` proto with one study named
//!   `TestStudy`. The tests compare the seed as bytes and never parse it.
//! - The tests' `SetUpSeedFileTrial()` does not call `FieldTrial::SetForced()`,
//!   since the stand-in in [`field_trial`] has no forced trials.
//!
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
