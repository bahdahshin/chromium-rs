// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `components/sync/model`, `components/sync/service` and
//! `components/password_manager/core/browser/leak_detection`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/sync/model/data_type_store_backend.h` and `.cc`:
//!   [`data_type_store_backend`].
//! - `components/sync/service/device_statistics_request_impl.h` and `.cc`:
//!   [`device_statistics_request_impl`].
//! - `components/sync/service/model_load_manager.h` and `.cc`:
//!   [`model_load_manager`].
//! - `components/sync/service/passphrase_type_metrics_provider.h` and `.cc`:
//!   [`passphrase_type_metrics_provider`].
//! - `components/sync/service/sync_prefs_policy_handler.h` and `.cc`:
//!   [`sync_prefs_policy_handler`].
//! - `components/password_manager/core/browser/leak_detection/bulk_leak_check_service.h`
//!   and `.cc`: [`bulk_leak_check_service`].
//!
//! ## Not ported
//!
//! - The default factory of `BulkLeakCheckService::BulkLeakCheckService` is not
//!   built. It is `LeakDetectionCheckFactoryImpl` of `components-password-manager-s13`,
//!   whose default services need a `CommutativeCipherLibrary`
//!   (`private_join_and_compute`, not in the source tree) and a production
//!   `Primitives` (BoringSSL, a trait only). [`bulk_leak_check_service::BulkLeakCheckService::new`]
//!   takes the factory as a parameter instead.
//!
//! ## Tests not ported
//!
//! None. Every `TEST_F` of these files is ported, in the module of its C++ file:
//! `data_type_store_backend_unittest.cc` in [`data_type_store_backend`],
//! `bulk_leak_check_service_unittest.cc` in [`bulk_leak_check_service`],
//! `model_load_manager_unittest.cc` in [`model_load_manager`],
//! `passphrase_type_metrics_provider_unittest.cc` in
//! [`passphrase_type_metrics_provider`] and
//! `device_statistics_request_impl_unittest.cc` in
//! [`device_statistics_request_impl`]. The fakes stand in for the sync service,
//! the identity manager, the network, gzip and the data type controller's model.
//!
//! ## Differences from the C++
//!
//! - leveldb is not in the tree. [`data_type_store_backend::LevelDb`] and
//!   [`data_type_store_backend::LevelDbEnv`] are the calls that the backend
//!   makes. The status-to-histogram mapping of leveldb_env is supplied by the
//!   caller as [`data_type_store_backend::LevelDbStatusUma`].
//! - Keys of the database are text. The records of a store have text ids.
//! - `DataTypeStoreBackend::CustomOnTaskRunnerDeleter` is
//!   [`data_type_store_backend::CustomOnTaskRunnerDeleter`]. The backend has no
//!   task runner, so its database is dropped at once, on the thread of the
//!   backend. A backend is not `Send`, so the C++ posting never happens.
//! - `DataTypeStoreBackend` keeps its database in an `Option`. A call on a
//!   backend that is not initialized returns the error of that call.
//! - The C++ `WeakPtr`s of the model load manager are generation numbers. A
//!   callback does nothing after `Stop()`, or after the next `LoadDesiredTypes()`
//!   for the stop callback, as in the C++.
//! - `ModelLoadManager` takes its timeout from a `TaskQueue`, and its timer is a
//!   delayed task on that queue. A type without a controller is skipped where
//!   the C++ `find()` result is dereferenced.
//! - `DeviceStatisticsRequestImpl` takes the identity manager, the network and
//!   gzip as traits, and the API key as a parameter, since the C++ reads it
//!   from the build's key cache. The result of a request is set once, when a
//!   response has been read.
//! - `PassphraseTypeMetricsProvider` takes the sync services as
//!   `Rc<dyn SyncService>`.
//! - `SyncPrefsPolicyHandler` shares the service as `Rc<RefCell<dyn SyncService>>`.
//!   Its observer calls change the user settings of that service, so the owner
//!   must not hold a borrow of the service while the service notifies its
//!   observers.
//! - `DeviceStatisticsIdentityManager::remove_access_token_from_cache` takes the
//!   account and the token. The consumer of the C++ call is not a parameter:
//!   the identity manager passes it.
//! - The gzip of [`device_statistics_request_impl`] is a trait. Its test fake
//!   returns the upload body unchanged, and the tests do not read the body.
//! - The tests of [`model_load_manager`] count the calls of the delegate, and
//!   read the counts where the C++ calls `VerifyAndClearExpectations`.
//! - The passphrase tests use fakes of `SyncService` and `SyncUserSettings`. The
//!   methods that the provider does not call panic when they are called.
//! - `BulkLeakCheckService` takes its factory, its clock and its histograms as
//!   parameters. While the bulk check is called, it is out of its slot, and the
//!   service counts its pending credentials itself. Calls that come in during
//!   such a call are queued. See [`bulk_leak_check_service`].

pub mod bulk_leak_check_service;
pub mod data_type_store_backend;
pub mod device_statistics_request_impl;
pub mod model_load_manager;
pub mod passphrase_type_metrics_provider;
pub mod sync_prefs_policy_handler;
