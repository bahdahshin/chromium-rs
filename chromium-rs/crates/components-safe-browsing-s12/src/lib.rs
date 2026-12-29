// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `components/metrics`,
//! `components/search_engines` and `components/safe_browsing`: the files of
//! slice `components-safe-browsing-s12`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The C++ `quiche::ObliviousHttpKeyConfigs` is not a crate of this tree. The
//!   key service takes the parser of the key configs as the trait
//!   `ohttp_key_service::ObliviousHttpKeyConfigsParser`.
//! - The build-time Google API key (`google_apis::GetAPIKey`) is not ported.
//!   The key service takes it as a closure, `OhttpKeyServiceDeps::api_key`.
//! - The `Histograms` recorded by the C++ `base::UmaHistogram*` macros are
//!   `chromium_base::metrics::Histograms`, which the caller passes in.
//!
//! ## Tests not ported
//!
//! Every C++ test of the slice is ported. `ohttp_key_service_unittest.cc` has
//! 29 `TEST_F` and one `TEST_P` with two instances, and each instance is a
//! test here. `choice_completion_metadata_store_unittest.cc` has 20 tests, not
//! the 25 the slice listed, and all 20 are ported.
//!
//! ## Differences from the C++
//!
//! - The C++ global `base::FeatureList` is passed to the code that reads it:
//!   `OhttpKeyServiceDeps::features` and the store's `features` argument. Tests
//!   swap the feature list where the C++ tests use `ScopedFeatureList`.
//! - `base::Time::Now()` and `version_info::GetVersion()` are not ported. The
//!   code that needs them takes the clock or the version as an argument.
//! - The timers of the key service are cancellable tasks posted to the
//!   `TaskQueue` of the service.
//! - A pref whose value has the wrong type is an invalid program: the store
//!   reports `ParseError::InvalidProgram` for it.
//! - A C++ `CHECK` that fails becomes a Rust `assert!`, for example the
//!   `SetDefaults()` ordering checks of the metrics name mapper.
//! - A missing registration of the program pref gives
//!   `ParseError::InvalidProgram` in the store. The C++ code has a
//!   `CHECK_DEREF` here, which is not ported.

pub mod choice_completion_metadata_store;
pub mod data_upload_config_downloader;
pub mod dwa_entry_builder_base;
pub mod http_util;
pub mod metrics_name_mapper;
pub mod ohttp_key_service;

#[cfg(test)]
mod test_support;
