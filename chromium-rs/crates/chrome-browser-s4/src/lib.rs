// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chrome/browser`: the ChromeOS login
//! network error screen, the image writer error strings, Context Hub feature
//! flags, DevTools HTTP dispatch parameters, Chrome Remote Desktop result
//! codes, ownership histograms, the browsing data remover constants, the
//! browser process interface, the ChromeOS platform keys service and the
//! rollback ONC helpers.
//!
//! The C++ files covered:
//! - `chrome/browser/ash/login/screens/network_error.{h,cc}`
//!   (module `network_error`)
//! - `chrome/browser/extensions/api/image_writer_private/error_constants.{h,cc}`
//!   (module `image_writer_error_constants`)
//! - `chrome/browser/context_hub/features.{h,cc}` (module `context_hub_features`)
//! - `chrome/browser/devtools/devtools_dispatch_http_request_params.{h,cc}`
//!   (module `devtools_dispatch_http_request_params`)
//! - `chrome/browser/ash/policy/remote_commands/crd/public/crd_session_result_codes.{h,cc}`
//!   (module `crd_session_result_codes`)
//! - `chrome/browser/ash/ownership/ownership_histograms.{h,cc}`
//!   (module `ownership_histograms`)
//! - `chrome/browser/browsing_data/chrome_browsing_data_remover_constants.h`
//!   (module `chrome_browsing_data_remover_constants`)
//! - `chrome/browser/browser_process.{h,cc}` (module `browser_process`)
//! - `chrome/browser/ash/platform_keys/platform_keys_service.{h,cc}`
//!   (module `platform_keys_service`)
//! - `chrome/browser/ash/net/rollback_network_config/rollback_onc_util.{h,cc}`
//!   (module `rollback_onc_util`)
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `chrome/browser/ash/platform_keys/platform_keys_service_nss.cc` is not in
//!   any slice. It defines the NSS-backed methods of
//!   `PlatformKeysServiceImpl` (`GenerateSymKey` to `IsKeyOnToken`, and
//!   `EncryptDecryptAES`). They are not ported, so `PlatformKeysServiceImpl`
//!   does not implement the `PlatformKeysService` trait yet. The rows of
//!   `PORTED.tsv` for them say so. The other methods and the delegate are
//!   ported.
//!
//! ## Tests not ported
//!
//! - `chrome/browser/ash/net/rollback_network_config/rollback_network_config_unittest.cc`
//!   has 28 `TEST_F`s of `RollbackNetworkConfigTest`. They run the class
//!   `RollbackNetworkConfig`, whose implementation file
//!   `rollback_network_config.cc` is in no slice. They are not ported. The
//!   ONC helpers that they call are tested in `rollback_onc_util`.
//! - `browser_process.{h,cc}`, `platform_keys_service.{h,cc}` and
//!   `rollback_onc_util.{h,cc}` have no unit test file. The platform keys
//!   browser tests (`platform_keys_service_browsertest.cc`) need a running
//!   browser and are not ported.
//! - The unit tests of the modules below were written from the C++ code,
//!   because the C++ files have no tests for them.
//!
//! ## Differences from the C++
//!
//! - `NetworkError::ErrorReasonString` panics for `ErrorReason::None`, where
//!   the C++ `NOTREACHED()` ends the process.
//! - The `operator<<` overloads for `UIState` and `ErrorState` are `Display`
//!   implementations.
//! - Feature parameters use `chromium_base::feature::FeatureParam`. The
//!   parent features of the `browser::context_hub::mojom` features are
//!   declared in `context_hub_features` with the names and default states of
//!   `context_hub.mojom`.
//! - `chrome_browsing_data_remover_constants` takes the Linux and ChromeOS
//!   build: `DATA_TYPE_WEB_APP_DATA` (Android only) is left out, and
//!   `ORIGIN_TYPE_EXTENSION` is defined, as in a desktop build with extensions.
//! - `devtools_dispatch_http_request_params` uses `BTreeMap` for the
//!   `flat_map` containers and `chromium_base::value::Dict` for the input.
//! - `browser_process`: `BrowserProcess` is a trait. Its accessors return
//!   `&dyn Any` (or `Option<&dyn Any>` where the C++ may return null), because
//!   the classes they return are in no slice. The accessors of the ChromeOS
//!   and the Linux builds are both in the trait; an implementation returns
//!   `None` for the accessors of the other system. The build flags
//!   `ENABLE_BACKGROUND_MODE` and `SAFE_BROWSING_AVAILABLE` are not in the
//!   source tree, so the accessors that they guard are in the trait as on a
//!   desktop build. `g_browser_process` is a per-thread value.
//! - `platform_keys_service`: the callbacks are `Box<dyn FnOnce>`. A null
//!   certificate list is `None`. The service methods take `&self`. The
//!   observers are held in an `Rc` that the shutdown callback also holds, so
//!   the observers are notified when the delegate is dropped. The UI thread
//!   checks use a `BrowserThreadRuntime` that is passed to
//!   `PlatformKeysServiceImpl::new`. `net::NSSCertDatabase` is the trait
//!   `NssCertDatabase`, which has no methods in this crate.
//! - `rollback_onc_util`: the C++ `base::DictValue` is
//!   `chromium_base::value::Dict`, and the lookups of the C++ `FindStr`,
//!   `FindDict` and `FindBool` are helper functions. The C++ `CHECK`s are
//!   `panic!`s. The const and non-const overloads of the C++ are two
//!   functions, with the suffix `_mut` for the non-const one.

pub mod browser_process;
pub mod chrome_browsing_data_remover_constants;
pub mod context_hub_features;
pub mod crd_session_result_codes;
pub mod devtools_dispatch_http_request_params;
pub mod image_writer_error_constants;
pub mod network_error;
pub mod ownership_histograms;
pub mod platform_keys_service;
pub mod rollback_onc_util;
