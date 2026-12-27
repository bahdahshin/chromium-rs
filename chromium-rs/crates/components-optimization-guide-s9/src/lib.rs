// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/optimization_guide/core/model_execution/manifest_broker/manifest_asset_manager_delegate.h` and `.cc`
//! - `components/optimization_guide/core/model_execution/manifest_broker/disk_space_status.h` and `.cc`
//! - `components/optimization_guide/core/model_execution/on_device_model_feature_adapter.h` and `.cc`
//! - `components/password_manager/core/browser/password_store/password_notes_table.h` and `.cc`
//! - `components/password_manager/core/browser/password_store/password_store_backend_metrics_recorder.h` and `.cc`
//! - `google_apis/gaia/gaia_auth_consumer.h` and `.cc`
//! - `google_apis/gaia/gaia_oauth_client.h` and `.cc`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The iOS branch of `PasswordNotesTable::MigrateTable`. It moves keychain
//!   items to os_crypt_async, and is compiled only for iOS.
//!
//! ## Tests not ported
//!
//! - `components/password_manager/core/browser/password_store/password_notes_table_unittest.cc`:
//!   all of its 6 `TEST_F`s. Each one creates a `LoginDatabase` on a file and
//!   runs the notes table through it. The class is declared in
//!   `login_database.h`, which is in the tree, but its implementation,
//!   `login_database.cc`, is in no slice, so the tests cannot run here.
//! - The C++ tests of `disk_space_status_unittest.cc`,
//!   `password_store_backend_metrics_recorder_unittest.cc`,
//!   `on_device_model_feature_adapter_unittest.cc` and
//!   `gaia_oauth_client_unittest.cc` are all ported. The death test
//!   `DiskSpaceStatusDeathTest.SynchronousDelegateCrashes` is a
//!   `#[should_panic]` test. The `TEST_P`s of the recorder test run for both
//!   `kAccount` and `kNone`.
//!
//! ## Differences from the C++
//!
//! - Global state is passed in. `DiskSpaceStatus` takes a `Clock`, and the
//!   `kOnDeviceModelCachesDiskSpaceCheck` feature parameters are read from a
//!   `FeatureList` argument instead of the global one.
//! - Histograms go to a `chromium_base::metrics::Histograms` that the caller
//!   passes in, instead of the global UMA functions. Latencies are recorded in
//!   milliseconds.
//! - `PasswordStoreBackendMetricsRecorder::default()` has no clock and no job.
//!   It records nothing, and its elapsed time is zero. Use `new` to
//!   record.
//! - `DiskSpaceStatus` callbacks run after the internal borrow is released, so
//!   they can call back into the status. A callback that the delegate runs
//!   before `get_free_disk_space` returns panics, as the C++ `CHECK` does.
//! - `ByteSize` (`base/byte_size.h`) is ported in `byte_size`, because no crate
//!   has it. Addition saturates, where the C++ addition overflows.
//! - `ManifestProvider` (`manifest_provider.h`) is ported in
//!   `manifest_provider`, because no crate has it.
//! - `GenerateIdFromHash` (`components/crx_file/id_util.cc`, which is in another
//!   slice) is copied as two lines into `manifest_asset_manager_delegate`.
//! - `ComponentState` comes from `components-bookmarks-s2`, where it is ported.
//! - `GaiaAuthConsumer::OAuthMultiloginResult` is an associated type, because
//!   its definition (`gaia_auth_fetcher.h`) is in no crate.
//! - `PasswordNotesTable` uses the `NotesDatabase` trait, which adds
//!   `get_last_change_count` to `sql::Database`, because `DatabaseHost` does
//!   not have it.
//! - `AndroidBackendError` (`android_backend_error.h`) is ported in
//!   `android_backend_error`, because no crate has it.
//! - `OnDeviceModelFeatureAdapter` is not a reference-counted class. The caller
//!   wraps it in an `Rc`. `substitution.h` (`CreateSubstitutions`,
//!   `SubstitutionResult`) and the request type of `MultimodalMessageReadView`
//!   have no crate, so they are traits of `on_device_model_feature_adapter`
//!   that the caller supplies. The response parser factory is a trait too,
//!   because `response_parser_factory.h` has no crate either. Its default,
//!   `CreateResponseParser`, is therefore the caller's. A position past the end
//!   of the model response makes the callback fail. Without a parser,
//!   `should_parse_response` does not suppress partial responses.
//! - `GaiaOAuthClient` takes a `GaiaOAuthEnvironment` in place of the
//!   `SharedURLLoaderFactory`. It supplies the network (`SimpleURLLoader`), the
//!   delayed task runner, the clock and the four URLs of `GaiaUrls`. The
//!   delegate is a `Weak` pointer. `net::BackoffEntry` takes a `'static` policy,
//!   since the C++ policy is a set of constants.
//!
pub mod android_backend_error;
pub mod byte_size;
pub mod disk_space_status;
pub mod gaia_auth_consumer;
pub mod gaia_oauth_client;
pub mod manifest_asset_manager_delegate;
pub mod manifest_provider;
pub mod on_device_model_feature_adapter;
pub mod password_notes_table;
pub mod password_store_backend_metrics_recorder;
