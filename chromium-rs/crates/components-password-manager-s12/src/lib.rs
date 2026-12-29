// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/metrics`, `components/leveldb_proto`
//! and `components/password_manager/core/browser/sync`.
//!
//! ## State
//!
//! This crate has not been accepted, because 80 C++ tests of the password sync
//! bridge and of the proto database are not ported, and the bridge has not
//! been compared with the C++.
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
//!   [`proto_database_impl`]. The class is ported. Its unit tests are not.
//! - `components/password_manager/core/browser/sync/password_sync_bridge.{h,cc}`
//!   as [`password_sync_bridge`]. The class and all its functions are ported.
//!   Its unit tests are not.
//!
//! ## Not ported
//!
//! - The unit tests of `proto_database_impl`, listed below.
//!
//! ## Tests not ported
//!
//! - `components/leveldb_proto/internal/proto_database_impl_unittest.cc`: the
//!   26 `TYPED_TEST` cases of `ProtoDatabaseImplTest`, each run for `TestProto`
//!   and for `ClientStruct`. Their fixture uses real temporary directories, a
//!   `SharedProtoDatabase` with its private members (`db_`, `task_runner_`,
//!   `weak_factory_`), and `ProtoDatabaseSelector::OnGetSharedDBClient`. None
//!   of these is ported in this crate yet.
//! - `components/password_manager/core/browser/sync/password_sync_bridge_unittest.cc`:
//!   the 54 `TEST` and `TEST_F` cases of `PasswordSyncBridgeTest`,
//!   `PasswordSyncBridgeMergeTest` and `PasswordSyncBridgeAccountStoreTest`.
//!   The class is ported in [`password_sync_bridge`], but no test is ported
//!   yet. They need a fake password store with a metadata store, and a fake
//!   change processor.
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
//! - `ProtoDatabaseImpl` has no current default task queue. Its callbacks run
//!   on the queue it was created with. It takes a [`components_leveldb_proto_s1::leveldb_database::DbContext`]
//!   with the environment that opens the databases.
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
