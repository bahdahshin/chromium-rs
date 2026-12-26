// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `components/update_client`: the protocol, the error
//! types, the network and patcher interfaces, cancellation, and the query
//! parameters.
//!
//! ## State
//!
//! This crate has not been accepted, because the operating system name for
//! ChromeOS and the product version are not right yet.
//!
//! ## C++ files covered
//!
//! - `activity_data_service.h`: [`activity_data_service`].
//! - `update_client_errors.h`: [`update_client_errors`].
//! - `network.h`, `network.cc`: [`network`].
//! - `net/resumable_file_writer.h`, `net/resumable_file_writer.cc`:
//!   [`net::resumable_file_writer`].
//! - `cancellation.h`, `cancellation.cc`: [`cancellation`].
//! - `command_line_config_policy.h`, `.cc`: [`command_line_config_policy`].
//! - `protocol_definition.h`: [`protocol_definition`].
//! - `protocol_parser.h`, `protocol_parser.cc`: [`protocol_parser`].
//! - `protocol_parser_json.h`, `.cc`: [`protocol_parser_json`].
//! - `pipeline_util.h`, `.cc`: [`pipeline_util`].
//! - `patcher.h`: [`patcher`]. `unzipper.h`: [`unzipper`].
//! - `task.h`: [`task`]. `task_traits.h`: [`task_traits`].
//! - `update_query_params.h`, `.cc`: [`update_query_params`].
//! - `update_query_params_delegate.h`, `.cc`: [`update_query_params_delegate`].
//! - `configurator.h`: [`configurator`], without the methods that need types
//!   of other slices (see below).
//! - `visitedlink/browser/visitedlink_delegate.h`: [`visitedlink_delegate`].
//! - `cbor/constants.h`: [`cbor_constants`]. `cbor/experiment_metrics.h`:
//!   [`cbor_experiment_metrics`]. `cbor/cbor_export.h` only defines the export
//!   macro, which has no use in Rust.
//!
//! ## Not ported
//!
//! - `configurator.h`: `GetCrxDownloaderFactory` (`CrxDownloaderFactory` has no
//!   crate), `GetPersistedData` (`PersistedData`), `GetProtocolHandlerFactory`
//!   (`ProtocolHandlerFactory`), and `GetCrxCache` (`CrxCache`). No crate has
//!   these types.
//! - `net/network_chromium.h`: `NetworkFetcherChromiumFactory::Create` returns
//!   a `NetworkFetcherChromium`, whose code is in `net/network_impl.cc`. That
//!   file is not in any crate, so the factory cannot be ported yet.
//! - `UpdateQueryParams::GetProdVersion` needs `version_info::GetVersionNumber`.
//!   That function is in `base/version_info`, which has no crate. The
//!   `components-feature-engagement-s1` crate takes it as a trait.
//!
//! ## Tests not ported
//!
//! - `update_query_params_unittest.cc`, `GetParams`: the first step, which
//!   compares `version_info::GetVersionNumber()` with `GetProdVersion()`, is not
//!   ported, because `GetProdVersion` is not. The rest of `GetParams` is ported.
//!
//! ## Differences from the C++
//!
//! - `base::Version` is [`version::Version`], a small type with the parts that
//!   are used here. No crate has `base::Version`.
//! - `os=` is `linux` on ChromeOS too. The C++ gives `cros` on ChromeOS builds,
//!   and this crate has no way to tell them apart.
//! - The product names are the non-branded values (`chromium`, `chromiumcrx`,
//!   `androidwebview`, `ioswebview`). The C++ gives the `chrome` and `chromecrx`
//!   names in Google Chrome builds.
//! - `Configurator::get_required_components` is always present. The C++ method
//!   exists only in Chrome for Testing builds.
//! - `os=` and `arch=` values that are not listed give `unknown`. The C++ build
//!   stops with `#error` on those systems.
//! - `base::FilePath` is `std::path::Path`, and `base::File` is
//!   `std::fs::File`.
//! - `UpdateQueryParamsDelegate::GetExtraParams` takes `&self`. The delegate
//!   is per thread, not a global.
//! - The file error mapping follows `base::File::OSErrorToFileError`, from the
//!   errno of the I/O error. An error without an errno gives `FAILED`.
//! - `ResumableFileWriter` uses `O_NOFOLLOW` only on Linux, where the value is
//!   `0o400000`. Other systems open without it.
//! - Callbacks are `Box<dyn FnOnce>` for `OnceCallback`, and `Rc<dyn Fn>` for
//!   `RepeatingCallback`. A cancellation callback is run with no borrow held.

pub mod activity_data_service;
pub mod cancellation;
pub mod cbor_constants;
pub mod cbor_experiment_metrics;
pub mod command_line_config_policy;
pub mod configurator;
pub mod net;
pub mod network;
pub mod patcher;
pub mod pipeline_util;
pub mod protocol_definition;
pub mod protocol_parser;
pub mod protocol_parser_json;
pub mod task;
pub mod task_traits;
pub mod unzipper;
pub mod update_client_errors;
pub mod update_query_params;
pub mod update_query_params_delegate;
pub mod version;
pub mod visitedlink_delegate;
