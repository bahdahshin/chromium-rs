// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/metrics`, `components/leveldb_proto`
//! and `components/password_manager/core/browser/sync`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/metrics/demographics/user_demographics.{h,cc}` as
//!   [`user_demographics`]. The unit tests are ported, including the
//!   parameterized test, which runs its cases in one loop.
//! - `components/metrics/dwa/dwa_recorder_interface.{h,cc}` as
//!   [`dwa_recorder_interface`].
//! - `components/metrics/field_trials_provider.{h,cc}` as
//!   [`field_trials_provider`]. The five unit tests are ported.
//! - `components/metrics/library_support/histogram_manager.{h,cc}` as
//!   [`histogram_manager`]. The unit test is ported.
//! - `components/leveldb_proto/internal/proto_database_impl.{h,cc}` as
//!   [`proto_database_impl`]. The class is ported, and the 26 typed unit
//!   tests are ported in `proto_database_impl/tests.rs`.
//! - `components/password_manager/core/browser/sync/password_sync_bridge.{h,cc}`
//!   as [`password_sync_bridge`]. The class, all its functions and its unit
//!   tests are ported. The tests use fakes for the password store, its
//!   metadata store and the change processor.
//!
//! ## Not ported
//!
//! Nothing is left out of the C++ files listed above.
//!
//! ## Tests not ported
//!
//! - `components/leveldb_proto/internal/proto_database_impl_unittest.cc`: all
//!   26 `TYPED_TEST` cases of `ProtoDatabaseImplTest` are ported in
//!   `proto_database_impl/tests.rs`, each run for `TestProto` and for
//!   `ClientStruct`. The four cases that open two databases through a provider
//!   (`InitUniqueTwiceShouldSucceed`, `InitUniqueThenSharedShouldSucceed`,
//!   `InitSharedThenUniqueShouldSucceed` and `InitSharedTwiceShouldSucceed`) use
//!   a local `ProviderForTests` with the `GetDB` of the C++ provider. The
//!   `ProtoDatabaseProvider` of `components-segmentation-platform-s6` is not used,
//!   because its `SharedProtoDatabase` trait has no `get_client_async`.
//!
//! The 54 tests of `password_sync_bridge_unittest.cc` are ported in
//! `password_sync_bridge/tests.rs`. `PasswordSyncBridgeMergeTest` has two
//! instances, one per `FormRetrievalResult` of its parameter.
//!
//! ## Differences from the C++
//!
//! - The C++ functions that depend on the platform take a `chromeos: bool`
//!   argument in the `_for` variants. The default functions use
//!   [`user_demographics::BUILD_IS_CHROMEOS`], which is `false` for Linux.
//! - `GetUserNoisedBirthYearAndGenderFromPrefs` takes the local time zone as an
//!   argument, because no crate provides `base::Time::LocalExplode`. Its tests
//!   use the UTC zone. `base::Time::FromString("22 Jul 2019 00:00:00 UDT")`
//!   does not parse the zone "UDT", so the C++ test instant is local time, which
//!   is 2019-07-22 00:00:00 UTC on a machine whose zone is UTC.
//! - The age check uses 64-bit arithmetic, so a stored birth year or offset
//!   cannot overflow it.
//! - `DwaRecorderInterface::create` returns the [`chromium_mojom::bindings::Receiver`]
//!   instead of making a self-owned receiver.
//! - `FieldTrialsProvider` takes the field trial list and the primitives as
//!   arguments, because there is no global `base::FieldTrialList` in this
//!   port. The field trial tests use a fake list. The fake keeps the rules the
//!   tests check: a trial that a runtime override applies to is left out, and
//!   the override group is reported once it is active. The fake is not the
//!   `base` implementation.
//! - `HistogramManager` has no process-wide `base::StatisticsRecorder`. The
//!   recorder is the [`histogram_manager::StatisticsRecorder`] trait. The
//!   singleton [`histogram_manager::HistogramManager::get_instance`] takes the
//!   function that creates the manager, which runs on the first call.
//! - The histogram denylist of the encoder is read when a [`histogram_manager::HistogramManager`]
//!   is created. The C++ code reads its feature parameter once, on the first
//!   encode, and keeps it for the process.
//! - The `migrate_TestDatabase1` and `migrate_TestDatabase2` parameters are
//!   stored in the feature list, as the C++ test sets them. Like the C++ code,
//!   the choice of the shared database reads only whether the shared migration
//!   feature is enabled, so both databases of each of the four cases use the
//!   shared path. The C++ comments of two of these cases say "unique".
//! - `ProtoDatabaseImpl` has no current default task queue. Its callbacks run
//!   on the queue it was created with. It takes a [`components_leveldb_proto_s1::leveldb_database::DbContext`]
//!   with the environment that opens the databases.
//! - `CreateSimpleOptions()` picks the write buffer size with
//!   `base::SysInfo::IsLowEndDeviceOrPartialLowEndModeEnabled()`. The Rust
//!   `ProtoDatabaseImpl` takes that value with
//!   [`proto_database_impl::ProtoDatabaseImpl::with_low_end_device`]. Its default
//!   is `false`, and `init` uses the value.
//! - The unit tests run the databases in an in-memory environment,
//!   [`components_leveldb_proto_s1::leveldb::MemoryEnv`], and the directories
//!   are paths in it. A test environment makes opening fail with an IO error, which
//!   is the C++ `kError` status. The shared database is a fake that gives
//!   clients and migration status, as the C++ `SharedProtoDatabase` does.
//!   `TestProto` is written in the test module, because `chromium-proto` has
//!   no `leveldb_proto::TestProto`.
//!
//! - `PasswordSyncBridge` takes the password store as
//!   `Rc<RefCell<dyn PasswordStoreSync>>`, and the metadata changes are
//!   buffered until the store writes them. See the module documentation of
//!   [`password_sync_bridge`].
//! - `DataTypeSyncBridge::get_data_for_commit` and
//!   `get_all_data_for_debugging` return an empty batch where the C++ returns
//!   `nullptr`, after the same `ReportError`.
//!
//! The `PORTED.tsv` file has one row for each function.

pub mod dwa_recorder_interface;
pub mod field_trials_provider;
pub mod histogram_manager;
pub mod password_sync_bridge;
pub mod proto_database_impl;
pub mod user_demographics;
